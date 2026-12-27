// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! EPUB 3.3 books from the model (W032, W174, EXP-09), as File > Export
//! To > EPUB of Pages 15.4 makes them: a title, an author, a cover (none,
//! the first page or a picture), a reflowable or a fixed layout, a
//! category, a language, a table of contents and the fonts inside.
//!
//! A reflowable book is the body as XHTML, a chapter for each paragraph
//! of the first level of the table of contents and for each break of a
//! page or a section, with the text in its styles, lists with their
//! labels, notes at the end of their chapter, tables and pictures in the
//! text. Pending changes are accepted and comments are left out, as
//! Pages does. What a page of a book cannot hold as Desk has it (shapes,
//! text boxes, charts, equations, 3D objects) goes as the picture of how
//! it looks, which the caller draws: `desk-filters` has no renderer.
//! A fixed layout book is a page of the book for each page of the
//! document, drawn by the caller as SVG.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use desk_model::table::Content;
use desk_model::{
    Alignment, Baseline, CELL_STYLE, Capitalization, ChangeKind, CharAttrs, CharFormat, Document,
    Field, LineSpacing, LineStyle, NodeId, ObjectKind, Paragraph, PictureFormat, Start, StyleId,
    Styles, spread,
};

use crate::FilterError;
use crate::cells;
use crate::css;

/// How the text of a book flows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EpubLayout {
    /// The text flows to the size of the screen and of the letters the
    /// reader chooses.
    #[default]
    Reflowable,
    /// Each page as it is in the document.
    Fixed,
}

/// The cover of a book.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum EpubCover {
    /// No cover.
    #[default]
    None,
    /// The first page of the document, which the text of the book then
    /// starts after.
    FirstPage,
    /// A picture, PNG or JPEG.
    Image(Vec<u8>),
}

/// What the EPUB tab of the export asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EpubOptions {
    /// The title of the book.
    pub title: String,
    /// Its author.
    pub author: String,
    /// Its cover.
    pub cover: EpubCover,
    /// How its text flows.
    pub layout: EpubLayout,
    /// Whether a reader shows the pages of a fixed layout two by two.
    pub two_pages: bool,
    /// Its category, as "Fiction"; empty for none.
    pub category: String,
    /// Its language, as a BCP 47 tag; empty for that of the document.
    pub language: String,
    /// Whether the table of contents of the book lists the paragraphs of
    /// the styles that the tables of contents of the document list, or
    /// only the chapters.
    pub use_toc: bool,
    /// Whether the fonts of the text go inside the book.
    pub embed_fonts: bool,
}

/// The file of a font, by family, weight and italic.
pub type FontFile<'a> = dyn Fn(&str, u16, bool) -> Option<Vec<u8>> + 'a;

/// What the caller gives that the model alone does not.
pub struct EpubExtras<'a> {
    /// A PNG of an object as it shows, by its identifier; none leaves the
    /// object out.
    pub picture: &'a dyn Fn(NodeId) -> Option<Vec<u8>>,
    /// The paragraph that starts on each page, or goes on from the page
    /// before when none starts there: the pages of the headings of a
    /// fixed layout book, and the page of objects fixed on a page.
    pub page_starts: &'a [NodeId],
    /// The paragraph at the top of the second page, where the text of a
    /// reflowable book with a cover of the first page starts, even when
    /// it went on from the first page.
    pub text_start: Option<NodeId>,
    /// The pages of the document as SVG, for a fixed layout and a cover
    /// of the first page.
    pub pages: &'a [Vec<u8>],
    /// The size of each of the pages, in points.
    pub page_sizes: &'a [(f64, f64)],
    /// The file of a font, by family, weight and italic, for the fonts
    /// that go inside.
    pub font: &'a FontFile<'a>,
    /// When the book was made, as `2026-11-29T12:00:00Z`.
    pub modified: &'a str,
}

impl Default for EpubExtras<'_> {
    fn default() -> Self {
        Self {
            picture: &|_| None,
            page_starts: &[],
            text_start: None,
            pages: &[],
            page_sizes: &[],
            font: &|_, _, _| None,
            modified: "2026-01-01T00:00:00Z",
        }
    }
}

/// The media type of EPUB.
pub const EPUB_MEDIA_TYPE: &str = "application/epub+zip";

/// Writes a document as an EPUB book.
pub fn write_epub(
    document: &Document,
    options: &EpubOptions,
    extras: &EpubExtras,
) -> Result<Vec<u8>, FilterError> {
    // The tables that read each other are computed once.
    let _work = desk_table::share_work();
    let mut book = Book::new(document, options, extras);
    match options.layout {
        EpubLayout::Reflowable => book.reflowable(),
        EpubLayout::Fixed => book.fixed(),
    }
    book.package()
}

/// Text in XML, with what XML gives meaning to escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Characters that XML 1.0 does not allow.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// The CSS of the letters of a run, as far as it differs from `base`.
fn char_css(format: &CharFormat, base: &CharFormat) -> String {
    let mut css = String::new();
    if format.font_family != base.font_family {
        let _ = write!(css, "font-family:{};", css::family(&format.font_family));
    }
    if format.font_size != base.font_size {
        let _ = write!(css, "font-size:{};", css::points(format.font_size));
    }
    if format.weight != base.weight {
        let _ = write!(css, "font-weight:{};", format.weight.value());
    }
    if format.italic != base.italic {
        css.push_str(if format.italic {
            "font-style:italic;"
        } else {
            "font-style:normal;"
        });
    }
    let lines = |f: &CharFormat| {
        let mut l = Vec::new();
        if f.underline != LineStyle::None {
            l.push("underline");
        }
        if f.strikethrough != LineStyle::None {
            l.push("line-through");
        }
        l
    };
    if lines(format) != lines(base) {
        let l = lines(format);
        let _ = write!(
            css,
            "text-decoration:{};",
            if l.is_empty() {
                "none".to_owned()
            } else {
                l.join(" ")
            }
        );
    }
    if format.color != base.color {
        let _ = write!(css, "{};", css::color("color", format.color));
    }
    if format.emphasis != base.emphasis {
        // The marks of CSS, with the prefix older readers know (W071).
        let style = match format.emphasis.mark {
            desk_model::EmphasisMark::None => "none",
            desk_model::EmphasisMark::Dot => "filled dot",
            desk_model::EmphasisMark::Circle => "open circle",
            desk_model::EmphasisMark::Disc => "filled double-circle",
            desk_model::EmphasisMark::Accent => "filled sesame",
        };
        let side = if format.emphasis.below {
            "under right"
        } else {
            "over right"
        };
        for prefix in ["", "-webkit-"] {
            let _ = write!(
                css,
                "{prefix}text-emphasis-style:{style};{prefix}text-emphasis-position:{side};"
            );
        }
    }
    if format.background != base.background {
        match format.background {
            Some(color) => {
                let _ = write!(css, "{};", css::color("background-color", color));
            }
            None => css.push_str("background-color:transparent;"),
        }
    }
    if format.baseline != base.baseline {
        css.push_str(match format.baseline {
            Baseline::Normal => "vertical-align:baseline;font-size:inherit;",
            Baseline::Superscript => "vertical-align:super;font-size:smaller;",
            Baseline::Subscript => "vertical-align:sub;font-size:smaller;",
        });
    }
    if format.capitalization != base.capitalization {
        css.push_str(match format.capitalization {
            Capitalization::None => "text-transform:none;font-variant:normal;",
            Capitalization::AllCaps => "text-transform:uppercase;",
            Capitalization::SmallCaps => "font-variant:small-caps;",
            Capitalization::Title | Capitalization::Start => "text-transform:capitalize;",
        });
    }
    if format.tracking != base.tracking {
        let _ = write!(
            css,
            "letter-spacing:{}em;",
            f64::from(format.tracking) / 1000.0
        );
    }
    css
}

/// Puts the label of a list item before its text, if it has one.
fn push_label(html: &mut String, item: Option<&desk_model::ListItem>) {
    if let Some(item) = item.filter(|item| !item.label.is_empty()) {
        let label = escape(&item.label);
        let _ = write!(html, "<span class=\"label\">{label}</span>");
    }
}

/// The CSS of the letters of a style, whole.
fn style_char_css(format: &CharFormat) -> String {
    let mut css = format!(
        "font-family:{};font-size:{};",
        css::family(&format.font_family),
        css::points(format.font_size)
    );
    let plain = CharFormat {
        font_family: format.font_family.clone(),
        font_size: format.font_size,
        ..CharFormat::default()
    };
    css.push_str(&char_css(format, &plain));
    if format.color == plain.color {
        let _ = write!(css, "{};", css::color("color", format.color));
    }
    css
}

/// The CSS of a paragraph style.
fn para_css(format: &desk_model::ParaFormat) -> String {
    let mut css = String::new();
    // The direction of the paragraph (W071).
    if format.direction.is_rtl() {
        css.push_str("direction:rtl;");
    }
    css.push_str(match format.alignment {
        // Where the text around it stands, as in a cell of a table.
        Alignment::Auto => "",
        Alignment::Left => "text-align:left;",
        Alignment::Center => "text-align:center;",
        Alignment::Right => "text-align:right;",
        Alignment::Justify => "text-align:justify;",
    });
    let _ = write!(
        css,
        "margin:{} {} {} {};text-indent:{};",
        css::points(format.space_before),
        css::points(format.right_indent),
        css::points(format.space_after),
        css::points(format.left_indent),
        css::points(format.first_line_indent)
    );
    match format.line_spacing {
        LineSpacing::Multiple { percent } => {
            let _ = write!(css, "line-height:{};", f64::from(percent) / 100.0 * 1.2);
        }
        LineSpacing::AtLeast(l) | LineSpacing::Exactly(l) => {
            let _ = write!(css, "line-height:{};", css::points(l));
        }
        LineSpacing::Between(_) => {}
    }
    if let Some(color) = format.background {
        let _ = write!(css, "{};", css::color("background-color", color));
    }
    css
}

/// The kind of a font file, by its first bytes: its extension and its
/// media type.
fn font_kind(data: &[u8]) -> Option<(&'static str, &'static str)> {
    match data.get(..4)? {
        b"OTTO" => Some(("otf", "font/otf")),
        b"\x00\x01\x00\x00" | b"true" => Some(("ttf", "font/ttf")),
        b"wOFF" => Some(("woff", "font/woff")),
        b"wOF2" => Some(("woff2", "font/woff2")),
        _ => None,
    }
}

/// A file of the book: its path inside `OEBPS`, its media type, its
/// properties in the manifest and its bytes.
struct Item {
    path: String,
    media_type: &'static str,
    properties: &'static str,
    data: Vec<u8>,
    /// Whether it is read in order, in the spine.
    spine: bool,
}

/// An entry of the table of contents of the book.
struct NavEntry {
    level: usize,
    title: String,
    href: String,
}

/// A chapter of a reflowable book, as it is written.
#[derive(Default)]
struct Chapter {
    body: String,
    notes: String,
}

struct Book<'a> {
    document: &'a Document,
    options: &'a EpubOptions,
    extras: &'a EpubExtras<'a>,
    items: Vec<Item>,
    nav: Vec<NavEntry>,
    language: String,
    /// The pictures written, by their bytes, and the path of each.
    pictures: HashMap<Vec<u8>, String>,
    /// The fonts used, by family, weight and italic.
    fonts: HashSet<(String, u16, bool)>,
    /// The CSS class of each paragraph style.
    classes: HashMap<StyleId, String>,
    /// The chapter of each paragraph of the body and the bookmarks.
    chapter_of: HashMap<NodeId, usize>,
    bookmarks: HashMap<String, usize>,
    /// The id in the book of each bookmark, unique even where two names
    /// make the same id, those ids, and the last number added to one of
    /// them, for the whole book.
    bookmark_ids: HashMap<String, String>,
    bookmarks_taken: HashSet<String>,
    bookmark_number: usize,
    /// The ids of bookmarks written.
    written_ids: HashSet<String>,
    /// Writing the text of a note, where a note mark has nowhere to go.
    in_note: bool,
    /// The notes in the order of their marks, with their numbers.
    note_numbers: HashMap<NodeId, String>,
    cover: Option<String>,
    /// The tables in the line of the paragraph being written, which go
    /// after it: XHTML holds no table inside a paragraph.
    after: String,
}

impl<'a> Book<'a> {
    fn new(document: &'a Document, options: &'a EpubOptions, extras: &'a EpubExtras<'a>) -> Self {
        let language = if options.language.trim().is_empty() {
            let tag = document.language();
            let tag = tag.tag();
            if tag.is_empty() || tag == "und" {
                "en".to_owned()
            } else {
                tag.to_owned()
            }
        } else {
            options.language.trim().to_owned()
        };
        Self {
            document,
            options,
            extras,
            items: Vec::new(),
            nav: Vec::new(),
            language,
            pictures: HashMap::new(),
            fonts: HashSet::new(),
            classes: HashMap::new(),
            chapter_of: HashMap::new(),
            bookmarks: HashMap::new(),
            bookmark_ids: HashMap::new(),
            bookmarks_taken: HashSet::new(),
            bookmark_number: 1,
            written_ids: HashSet::new(),
            in_note: false,
            note_numbers: HashMap::new(),
            cover: None,
            after: String::new(),
        }
    }

    fn title(&self) -> String {
        let title = self.options.title.trim();
        if title.is_empty() {
            let own = self.document.metadata().title.trim();
            if own.is_empty() {
                "Untitled".to_owned()
            } else {
                own.to_owned()
            }
        } else {
            title.to_owned()
        }
    }

    /// The path of a picture in the book, written once.
    fn picture(&mut self, data: Vec<u8>) -> Option<String> {
        if let Some(path) = self.pictures.get(&data) {
            return Some(path.clone());
        }
        let (extension, media_type) = if data.starts_with(b"\x89PNG") {
            ("png", "image/png")
        } else if data.starts_with(&[0xFF, 0xD8]) {
            ("jpg", "image/jpeg")
        } else if data.starts_with(b"<?xml") || data.starts_with(b"<svg") {
            ("svg", "image/svg+xml")
        } else {
            return None;
        };
        let path = format!("images/image{}.{extension}", self.pictures.len() + 1);
        self.items.push(Item {
            path: path.clone(),
            media_type,
            properties: "",
            data: data.clone(),
            spine: false,
        });
        self.pictures.insert(data, path.clone());
        Some(path)
    }

    /// The picture of an object: its own when it is a plain PNG or JPEG,
    /// or as the caller draws it.
    fn object_picture(&mut self, id: NodeId) -> Option<String> {
        let object = self.document.objects().get(id)?;
        let plain = object.picture.is_plain()
            && object.style.stroke.is_none()
            && object.style.shadow.is_none()
            && object.style.frame.is_none()
            && object.style.opacity == 100
            && object.rotation == 0
            && !object.flip_horizontal
            && !object.flip_vertical;
        let own = match &object.kind {
            ObjectKind::Image(picture)
                if matches!(picture.format(), PictureFormat::Png | PictureFormat::Jpeg) =>
            {
                Some(picture.data().to_vec())
            }
            _ => None,
        };
        let data = match own {
            Some(own) if plain => own,
            own => (self.extras.picture)(id).or(own)?,
        };
        self.picture(data)
    }

    /// An object as an element of XHTML: a table, or a picture of its
    /// size that a narrow screen makes smaller.
    fn object(&mut self, id: NodeId, block: bool, here: usize) -> String {
        let Some(object) = self.document.objects().get(id) else {
            return String::new();
        };
        if let ObjectKind::Table(_) = &object.kind {
            let table = self.table(id, here);
            if block {
                return table;
            }
            self.after.push_str(&table);
            return String::new();
        }
        // Its description says what it is (W163), or else its caption,
        // when it shows one.
        let description = object.picture.description.as_deref().map_or_else(
            || {
                object
                    .captions
                    .as_deref()
                    .filter(|c| c.caption.shown)
                    .map(|c| {
                        let lines: Vec<String> =
                            c.caption.paragraphs.iter().map(Paragraph::text).collect();
                        lines.join(" ")
                    })
                    .unwrap_or_default()
            },
            str::to_owned,
        );
        let Some(path) = self.object_picture(id) else {
            return String::new();
        };
        let image = format!(
            "<img src=\"../{}\" alt=\"{}\" style=\"width:{};max-width:100%\"/>",
            escape(&path),
            escape(&description),
            css::points(object.frame.width)
        );
        if block {
            format!("<div class=\"figure\">{image}</div>\n")
        } else {
            image
        }
    }

    /// A table as XHTML, with the values as its cells show them.
    fn table(&mut self, id: NodeId, here: usize) -> String {
        let document = self.document;
        let Some(object) = document.objects().get(id) else {
            return String::new();
        };
        let ObjectKind::Table(t) = &object.kind else {
            return String::new();
        };
        let locale = document.locale();
        let values = document.table_values(t, desk_table::now(), &locale);
        // The columns from the right, and the text of the cells from
        // right to left, as Desk lays them out (W139).
        let mut out = String::from(if t.options.right_to_left {
            "<table dir=\"rtl\">\n"
        } else {
            "<table>\n"
        });
        let (lines, letters) = desk_model::table_look(&t.style, t.options.right_to_left);
        let styles = document.styles().with_cell_look(lines, letters);
        let base = styles.resolve_character(CELL_STYLE, None, &CharAttrs::default());
        for r in 0..t.rows() {
            out.push_str("<tr>");
            for c in 0..t.cols() {
                let span = t.span(r, c);
                if span.col != c || span.row != r {
                    continue;
                }
                let cell = t.cell(r, c);
                let style = &cell.style;
                let header = r < t.header_rows() || c < t.header_cols();
                let tag = if header { "th" } else { "td" };
                let mut css = String::new();
                let look = cells::cell_look(&styles, t, r, c);
                // More than letters goes on the paragraphs of the cell.
                let letters_only = style.text.is_of_letters();
                if letters_only {
                    let text = desk_model::look_in(t, t.region(r, c), style, &styles);
                    let format = styles.resolve_character(CELL_STYLE, None, text.letters());
                    css.push_str(&char_css(&format, &base));
                }
                // The text of a header can need the color under it.
                let own = style.fill.is_some();
                let fill = t
                    .background(r, c)
                    .filter(|c| own || *c != desk_model::Rgba::WHITE);
                if let Some(fill) = fill {
                    let _ = write!(
                        css,
                        "background-color:#{:02x}{:02x}{:02x};",
                        fill.r, fill.g, fill.b
                    );
                }
                if style.inset.is_some() {
                    let inset = desk_model::Length::from_pt(f64::from(t.inset(r, c)) / 1000.0);
                    let _ = write!(css, "padding:{};", css::points(inset));
                }
                let shown = t.shown(&values, r, c, &locale);
                let stands = styles.resolve_paragraph(look.style(), look.attrs());
                css.push_str(match stands.alignment {
                    // Numbers end where the text of the cell would end,
                    // as Desk lays them out; the cells of a table from
                    // right to left read from right to left (W139).
                    Alignment::Auto if shown.numeric => "text-align:end;",
                    Alignment::Auto => "",
                    Alignment::Left => "text-align:left;",
                    Alignment::Center => "text-align:center;",
                    Alignment::Right => "text-align:right;",
                    Alignment::Justify => "text-align:justify;",
                });
                let _ = write!(out, "<{tag}");
                if span.cols > 1 {
                    let _ = write!(out, " colspan=\"{}\"", span.cols);
                }
                if span.rows > 1 {
                    let _ = write!(out, " rowspan=\"{}\"", span.rows);
                }
                if !css.is_empty() {
                    let _ = write!(out, " style=\"{}\"", escape(&css));
                }
                out.push('>');
                let lines = match &cell.content {
                    Content::Text(text) if !text.is_plain() && letters_only => {
                        self.cell_text(&text.paragraphs(), &styles, here)
                    }
                    content if !letters_only && !shown.text.is_empty() => {
                        let text = match content {
                            Content::Text(text) => text.clone(),
                            _ => shown.text.as_str().into(),
                        };
                        let text = spread(&look, &text.paragraphs(), Some(document.styles()));
                        self.cell_text(&text, &styles, here)
                    }
                    _ => {
                        let lines: Vec<String> = shown.text.split('\n').map(escape).collect();
                        lines.join("<br/>")
                    }
                };
                // As the links of the text, but those to a page (B-079).
                let link = t.link(&values, r, c);
                match link.filter(|l| desk_model::linked_page(l).is_none()) {
                    Some(link) => {
                        let href = escape(&self.href(link, here));
                        let _ = write!(out, "<a href=\"{href}\">{lines}</a>");
                    }
                    None => out.push_str(&lines),
                }
                let _ = write!(out, "</{tag}>");
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
        out
    }

    /// The paragraphs of a cell with looks of their own (B-317), over the
    /// look that the cell has in the page.
    fn cell_text(&mut self, paragraphs: &[Paragraph], styles: &Styles, here: usize) -> String {
        let mut html = String::new();
        for (paragraph, item) in paragraphs.iter().zip(styles.list_items(paragraphs)) {
            let own = |css: &str| format!("<p style=\"{}\">", escape(css));
            html.push_str(&if cells::is_as_cell(paragraph) {
                own("margin:0")
            } else if paragraph.style() != CELL_STYLE && paragraph.attrs().is_empty() {
                format!("<p class=\"{}\">", self.class(paragraph.style()))
            } else {
                let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
                own(&para_css(&format))
            });
            push_label(&mut html, item.as_ref());
            let mut none = Chapter::default();
            self.runs(paragraph, &mut html, &mut none, &mut 0, here);
            html.push_str("</p>");
        }
        html
    }

    /// The CSS class of a paragraph style, made once.
    fn class(&mut self, style: StyleId) -> String {
        if let Some(class) = self.classes.get(&style) {
            return class.clone();
        }
        let class = format!("s{}", self.classes.len() + 1);
        self.classes.insert(style, class.clone());
        class
    }

    /// The stylesheet: a class for each paragraph style used, and the
    /// fonts inside.
    fn stylesheet(&mut self) -> String {
        let styles = self.document.styles();
        let mut css = String::from(
            "body { margin: 0; padding: 0 1em; }\n\
             p, h1, h2, h3, h4, h5, h6 { margin: 0; }\n\
             .figure { text-align: center; margin: 0.5em 0; }\n\
             table { border-collapse: collapse; margin: 0.5em 0; }\n\
             td, th { border: 1px solid #999; padding: 0.2em 0.4em; vertical-align: top; }\n\
             .label { display: inline-block; min-width: 1.5em; text-indent: 0; }\n\
             aside.notes { border-top: 1px solid #999; margin-top: 1em; font-size: 0.9em; }\n",
        );
        // Vertical text: lines from top to bottom, from the right (W071).
        if self.document.page_setup().turns_text() {
            css.push_str(
                "html { writing-mode: vertical-rl; -webkit-writing-mode: vertical-rl; \
                 -epub-writing-mode: vertical-rl; }\n",
            );
        }
        let mut classes: Vec<(StyleId, String)> =
            self.classes.iter().map(|(s, c)| (*s, c.clone())).collect();
        classes.sort_by(|a, b| a.1.cmp(&b.1));
        for (style, class) in classes {
            let para = styles.resolve_paragraph(style, &desk_model::ParaAttrs::default());
            let chars = styles.resolve_character(style, None, &CharAttrs::default());
            let _ = writeln!(
                css,
                ".{class} {{ {}{} }}",
                style_char_css(&chars),
                para_css(&para)
            );
        }
        if self.options.embed_fonts {
            let mut fonts: Vec<(String, u16, bool)> = self.fonts.iter().cloned().collect();
            fonts.sort();
            // A file that serves several weights, or a family that falls
            // back to another, goes in the book once.
            let mut written: HashMap<Vec<u8>, String> = HashMap::new();
            for (family, weight, italic) in fonts {
                let Some(data) = (self.extras.font)(&family, weight, italic) else {
                    continue;
                };
                let Some((extension, media_type)) = font_kind(&data) else {
                    continue;
                };
                let path = match written.get(&data) {
                    Some(path) => path.clone(),
                    None => {
                        let path = format!("fonts/font{}.{extension}", written.len() + 1);
                        written.insert(data.clone(), path.clone());
                        self.items.push(Item {
                            path: path.clone(),
                            media_type,
                            properties: "",
                            data,
                            spine: false,
                        });
                        path
                    }
                };
                let _ = writeln!(
                    css,
                    "@font-face {{ font-family: {}; font-weight: {weight}; font-style: {}; src: url(\"../{path}\"); }}",
                    css::family(&family),
                    if italic { "italic" } else { "normal" }
                );
            }
        }
        css
    }

    /// A page of XHTML, with its title and its body.
    fn xhtml(&self, title: &str, head: &str, body: &str) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE html>\n\
             <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{lang}\" lang=\"{lang}\">\n\
             <head>\n<meta charset=\"UTF-8\"/>\n<title>{title}</title>\n{head}</head>\n\
             <body>\n{body}</body>\n</html>\n",
            lang = escape(&self.language),
            title = escape(title),
        )
        .into_bytes()
    }

    /// The paragraphs that a reflowable book holds: after the first page
    /// when the cover is the first page.
    fn first_paragraph(&self) -> usize {
        if self.options.cover != EpubCover::FirstPage {
            return 0;
        }
        let Some(second) = self
            .extras
            .text_start
            .as_ref()
            .or(self.extras.page_starts.get(1))
        else {
            return 0;
        };
        self.document
            .body()
            .iter()
            .position(|p| p.id() == *second)
            .unwrap_or(0)
    }

    /// Where the chapters start: at the paragraphs of the first level of
    /// the table of contents, and at the breaks of pages and sections.
    fn chapters(&self, first: usize) -> Vec<usize> {
        let document = self.document;
        let styles = document.styles();
        let top = document.text_settings().toc.levels.first().map(|l| l.style);
        let mut starts = vec![first];
        let mut text_since = false;
        for (i, paragraph) in document.body().iter().enumerate().skip(first) {
            let format = styles.resolve_paragraph(paragraph.style(), paragraph.attrs());
            let breaks = format.page_break_before
                || paragraph
                    .attrs()
                    .start
                    .clone()
                    .flatten()
                    .is_some_and(|s| matches!(&*s, Start::Section(..)))
                || (Some(paragraph.style()) == top
                    && paragraph.attrs().toc_entry.flatten().is_none());
            if breaks && text_since && starts.last() != Some(&i) {
                starts.push(i);
                text_since = false;
            }
            if !paragraph.text().trim().is_empty() {
                text_since = true;
            }
        }
        starts
    }

    fn reflowable(&mut self) {
        let document = self.document;
        let styles = document.styles();
        let body: Vec<&Paragraph> = document.body().iter().collect();
        let first = self.first_paragraph();
        let starts = self.chapters(first);
        // Which chapter each paragraph and bookmark is in, for the links.
        for (n, window) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(body.len());
            for paragraph in body.get(*window..end).unwrap_or_default() {
                self.chapter_of.insert(paragraph.id(), n);
                for run in paragraph.runs() {
                    if let Some(Some(name)) = &run.attrs.bookmark {
                        self.bookmarks.entry(name.to_string()).or_insert(n);
                        self.bookmark_anchor(name);
                    }
                }
            }
        }
        // The objects that float, by the paragraph they are anchored to.
        let mut anchored: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        let first_id = body.first().map(|p| p.id());
        for object in document.objects().iter() {
            let paragraph = match object.anchor {
                desk_model::Anchor::Paragraph(p, _) => Some(p),
                desk_model::Anchor::Page(page) => self
                    .extras
                    .page_starts
                    .get(page as usize)
                    .copied()
                    .or(first_id),
                _ => None,
            };
            if let Some(p) = paragraph {
                anchored.entry(p).or_default().push(object.id);
            }
        }
        let items = styles.list_items(body.iter().copied());
        let toc = &document.text_settings().toc;
        let mut chapters: Vec<Chapter> = Vec::new();
        let mut note_count = 0u32;
        for (n, start) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(body.len());
            let mut chapter = Chapter {
                body: String::new(),
                notes: String::new(),
            };
            // A paragraph whose break a deletion took goes on in the next.
            let mut open: Option<(String, &'static str)> = None;
            for index in *start..end {
                let Some(paragraph) = body.get(index) else {
                    continue;
                };
                let style = paragraph.style();
                let format = styles.resolve_paragraph(style, paragraph.attrs());
                for object in anchored.get(&paragraph.id()).cloned().unwrap_or_default() {
                    let element = self.object(object, true, n);
                    chapter.body.push_str(&element);
                }
                // A table of contents of the document: the book has its own.
                if paragraph.attrs().toc_entry.flatten().is_some() {
                    continue;
                }
                let level = toc.levels.iter().position(|l| l.style == style);
                let (tag, mut html) = match open.take() {
                    Some((html, tag)) => (tag, html),
                    None => {
                        let tag = match level {
                            Some(0) => "h1",
                            Some(1) => "h2",
                            Some(2) => "h3",
                            Some(3) => "h4",
                            Some(4) => "h5",
                            Some(_) => "h6",
                            None => "p",
                        };
                        let class = self.class(style);
                        let mut html = format!("<{tag} class=\"{class}\" id=\"p{index}\"");
                        let mut own = para_css(&format);
                        let base_format =
                            styles.resolve_paragraph(style, &desk_model::ParaAttrs::default());
                        let base = para_css(&base_format);
                        // A paragraph from left to right in a style from
                        // right to left says so over its class (W071).
                        if base_format.direction.is_rtl() && !format.direction.is_rtl() {
                            own.insert_str(0, "direction:ltr;");
                        }
                        if own != base {
                            let _ = write!(html, " style=\"{}\"", escape(&own));
                        }
                        html.push('>');
                        push_label(&mut html, items.get(index).and_then(Option::as_ref));
                        if let Some(level) = level
                            && self.options.use_toc
                        {
                            self.nav.push(NavEntry {
                                level,
                                title: paragraph.text().replace(desk_model::FIELD_CHARACTER, ""),
                                href: format!("chapter{}.xhtml#p{index}", n + 1),
                            });
                        }
                        (tag, html)
                    }
                };
                self.runs(paragraph, &mut html, &mut chapter, &mut note_count, n);
                let joined = paragraph.attrs().break_change.flatten().is_some_and(|c| {
                    document
                        .changes()
                        .get(c)
                        .is_some_and(|c| c.kind == ChangeKind::Deletion)
                });
                if joined && index + 1 < end {
                    open = Some((html, tag));
                    continue;
                }
                let _ = writeln!(html, "</{tag}>");
                chapter.body.push_str(&html);
                chapter.body.push_str(&std::mem::take(&mut self.after));
            }
            if let Some((mut html, tag)) = open.take() {
                let _ = writeln!(html, "</{tag}>");
                chapter.body.push_str(&html);
                chapter.body.push_str(&std::mem::take(&mut self.after));
            }
            chapters.push(chapter);
        }
        let css = self.stylesheet();
        self.items.push(Item {
            path: "css/style.css".to_owned(),
            media_type: "text/css",
            properties: "",
            data: css.into_bytes(),
            spine: false,
        });
        let head = "<link rel=\"stylesheet\" type=\"text/css\" href=\"../css/style.css\"/>\n";
        let title = self.title();
        // Without the styles of a table of contents, the book lists its
        // chapters.
        let by_chapters = self.nav.is_empty();
        for (n, chapter) in chapters.into_iter().enumerate() {
            let mut body = chapter.body;
            if !chapter.notes.is_empty() {
                let _ = write!(body, "<aside class=\"notes\">\n{}</aside>\n", chapter.notes);
            }
            if by_chapters {
                let text = first_words(&body);
                self.nav.push(NavEntry {
                    level: 0,
                    title: if text.is_empty() {
                        format!("{title} {}", n + 1)
                    } else {
                        text
                    },
                    href: format!("chapter{}.xhtml", n + 1),
                });
            }
            let data = self.xhtml(&title, head, &body);
            self.items.push(Item {
                path: format!("text/chapter{}.xhtml", n + 1),
                media_type: "application/xhtml+xml",
                properties: "",
                data,
                spine: true,
            });
        }
        if self.nav.is_empty() {
            self.nav.push(NavEntry {
                level: 0,
                title,
                href: "chapter1.xhtml".to_owned(),
            });
        }
    }

    /// The id in the book of a bookmark: its name made fit for an id,
    /// with a number when another name made the same.
    fn bookmark_anchor(&mut self, name: &str) -> String {
        if let Some(id) = self.bookmark_ids.get(name) {
            return id.clone();
        }
        let base = bookmark_id(name);
        let mut id = base.clone();
        // The number only grows, so that thousands of names that make one
        // id do not each try every number again, as in Word (S-018).
        while !self.bookmarks_taken.insert(id.clone()) {
            self.bookmark_number += 1;
            id = format!("{base}-{}", self.bookmark_number);
        }
        self.bookmark_ids.insert(name.to_owned(), id.clone());
        id
    }

    /// The text of a paragraph, with its links, bookmarks, fields, notes
    /// and objects in the line.
    fn runs(
        &mut self,
        paragraph: &Paragraph,
        html: &mut String,
        chapter: &mut Chapter,
        note_count: &mut u32,
        here: usize,
    ) {
        let document = self.document;
        let styles = document.styles();
        let style = paragraph.style();
        let base = styles.resolve_character(style, None, &CharAttrs::default());
        let mut link_open = false;
        let mut current_link: Option<String> = None;
        // The reading of the ruby open, inside the link (W071).
        let mut ruby_open: Option<std::sync::Arc<str>> = None;
        let close_ruby = |html: &mut String, ruby: &mut Option<std::sync::Arc<str>>| {
            if let Some(reading) = ruby.take() {
                let _ = write!(html, "<rt>{}</rt></ruby>", escape(&reading));
            }
        };
        for run in paragraph.runs() {
            let format = styles.resolve_character(style, run.style, &run.attrs);
            // Pending changes are accepted: deleted text goes.
            if let Some(change) = format.change
                && document
                    .changes()
                    .get(change)
                    .is_some_and(|c| c.kind == ChangeKind::Deletion)
            {
                continue;
            }
            self.fonts.insert((
                format.font_family.to_string(),
                format.weight.value(),
                format.italic,
            ));
            // A link to a page of a page layout document has no place in
            // a book, whose pages flow: its text is kept without it
            // (B-079).
            let link = format
                .link
                .as_deref()
                .filter(|l| desk_model::linked_page(l).is_none())
                .map(|l| self.href(l, here));
            if link != current_link {
                close_ruby(html, &mut ruby_open);
                if link_open {
                    html.push_str("</a>");
                    link_open = false;
                }
                if let Some(href) = &link {
                    let _ = write!(html, "<a href=\"{}\">", escape(href));
                    link_open = true;
                }
                current_link = link;
            }
            // A field has no reading of its own: its text is worked out.
            let ruby = if matches!(run.attrs.field, Some(Some(_))) {
                None
            } else {
                format.ruby.clone()
            };
            if ruby != ruby_open {
                close_ruby(html, &mut ruby_open);
                if ruby.is_some() {
                    html.push_str("<ruby>");
                    ruby_open = ruby;
                }
            }
            if let Some(Some(name)) = &run.attrs.bookmark {
                let id = self.bookmark_anchor(name);
                if self.written_ids.insert(id.clone()) {
                    let _ = write!(html, "<span id=\"{id}\"></span>");
                }
            }
            let css = char_css(&format, &base);
            let mut text = String::new();
            if let Some(Some(field)) = &run.attrs.field {
                for _ in run
                    .text()
                    .chars()
                    .filter(|c| *c == desk_model::FIELD_CHARACTER)
                {
                    text.push_str(&self.field(field, chapter, note_count, here));
                }
            } else {
                for c in run.text().chars() {
                    match c {
                        '\t' => text.push(' '),
                        desk_model::LINE_BREAK => text.push_str("<br/>"),
                        desk_model::FIELD_CHARACTER => {}
                        c => text.push_str(&escape(&c.to_string())),
                    }
                }
            }
            if text.is_empty() {
                continue;
            }
            // The mark of a note is a link of its own, which a link cannot
            // hold.
            let nested = link_open && text.contains("<a ");
            if nested {
                close_ruby(html, &mut ruby_open);
                html.push_str("</a>");
            }
            if css.is_empty() {
                html.push_str(&text);
            } else {
                let _ = write!(html, "<span style=\"{}\">{text}</span>", escape(&css));
            }
            if nested && let Some(href) = &current_link {
                let _ = write!(html, "<a href=\"{}\">", escape(href));
            }
        }
        close_ruby(html, &mut ruby_open);
        if link_open {
            html.push_str("</a>");
        }
    }

    /// Where a link of the document goes in the book.
    fn href(&self, link: &str, here: usize) -> String {
        if let Some(name) = link.strip_prefix('#') {
            let id = self
                .bookmark_ids
                .get(name)
                .cloned()
                .unwrap_or_else(|| bookmark_id(name));
            return match self.bookmarks.get(name) {
                Some(n) if *n == here => format!("#{id}"),
                Some(n) => format!("chapter{}.xhtml#{id}", n + 1),
                None => format!("#{id}"),
            };
        }
        link.to_owned()
    }

    /// A field as text of the book. The numbers of pages mean nothing
    /// where the text flows, and go.
    fn field(
        &mut self,
        field: &Field,
        chapter: &mut Chapter,
        note_count: &mut u32,
        here: usize,
    ) -> String {
        match field {
            Field::PageNumber { .. } | Field::PageCount { .. } | Field::PageOf { .. } => {
                String::new()
            }
            Field::DateTime { shown, .. } => escape(shown),
            Field::FileName { shown, .. } => escape(shown),
            Field::Merge {
                name,
                shown,
                single_line,
                ..
            } => escape(&match shown {
                Some(t) if *single_line => desk_model::one_line(t),
                Some(t) => t.to_string(),
                None => format!("«{name}»"),
            }),
            Field::NoteMark { note } => self.note(*note, chapter, note_count),
            Field::ObjectMark { object } => self.object(*object, false, here),
        }
    }

    /// The mark of a note, and the note at the end of its chapter.
    fn note(&mut self, id: NodeId, chapter: &mut Chapter, count: &mut u32) -> String {
        if self.in_note {
            return String::new();
        }
        let Some(note) = self.document.notes().get(id).cloned() else {
            return String::new();
        };
        if self.note_numbers.contains_key(&id) {
            return String::new();
        }
        *count += 1;
        let format = self.document.text_settings().notes.format;
        let label = note
            .mark
            .as_deref()
            .map(str::to_owned)
            .unwrap_or_else(|| format.label(*count));
        self.note_numbers.insert(id, label.clone());
        let n = *count;
        let mut text = String::new();
        // The tables in the line of the paragraph that holds the mark wait
        // while the note takes its own.
        let after = std::mem::take(&mut self.after);
        self.in_note = true;
        for paragraph in note.paragraphs.iter() {
            let mut html = String::from("<p>");
            let mut inner = Chapter {
                body: String::new(),
                notes: String::new(),
            };
            let mut none = 0;
            self.runs(paragraph, &mut html, &mut inner, &mut none, usize::MAX);
            html.push_str("</p>");
            text.push_str(&html);
            text.push_str(&std::mem::take(&mut self.after));
        }
        self.in_note = false;
        self.after = after;
        let _ = writeln!(
            chapter.notes,
            "<aside epub:type=\"footnote\" id=\"note{n}\"><p><a href=\"#ref{n}\">{}</a></p>{text}</aside>",
            escape(&label)
        );
        format!(
            "<sup><a epub:type=\"noteref\" id=\"ref{n}\" href=\"#note{n}\">{}</a></sup>",
            escape(&label)
        )
    }

    /// The size of a page in CSS pixels, a point each.
    fn page_size(&self, page: usize) -> (f64, f64) {
        let (width, height) = self
            .extras
            .page_sizes
            .get(page)
            .copied()
            .unwrap_or((595.0, 842.0));
        (width.round().max(1.0), height.round().max(1.0))
    }

    fn fixed(&mut self) {
        let title = self.title();
        let pages = self.extras.pages;
        let skip = usize::from(self.options.cover == EpubCover::FirstPage && pages.len() > 1);
        for (n, svg) in pages.iter().enumerate().skip(skip) {
            let (w, h) = self.page_size(n);
            let head = format!(
                "<meta name=\"viewport\" content=\"width={w}, height={h}\"/>\n<style>body {{ margin: 0; }} img {{ display: block; }}</style>\n"
            );
            let path = format!("images/page{}.svg", n + 1);
            self.items.push(Item {
                path: path.clone(),
                media_type: "image/svg+xml",
                properties: "",
                data: svg.clone(),
                spine: false,
            });
            let body =
                format!("<img src=\"../{path}\" alt=\"\" style=\"width:{w}px;height:{h}px\"/>\n");
            let data = self.xhtml(&title, &head, &body);
            self.items.push(Item {
                path: format!("text/page{}.xhtml", n + 1),
                media_type: "application/xhtml+xml",
                properties: "",
                data,
                spine: true,
            });
        }
        // The table of contents: the pages of the headings, when asked.
        let document = self.document;
        let toc = &document.text_settings().toc;
        if self.options.use_toc && !toc.levels.is_empty() {
            // The first page each paragraph is at the start of.
            let mut first_page: HashMap<NodeId, usize> = HashMap::new();
            for (page, start) in self.extras.page_starts.iter().enumerate() {
                first_page.entry(*start).or_insert(page);
            }
            let mut page = 0usize;
            for paragraph in document.body().iter() {
                if let Some(start) = first_page.get(&paragraph.id()) {
                    page = page.max(*start);
                }
                if paragraph.attrs().toc_entry.flatten().is_some() {
                    continue;
                }
                if let Some(level) = toc.levels.iter().position(|l| l.style == paragraph.style())
                    && page >= skip
                    && page < pages.len()
                {
                    self.nav.push(NavEntry {
                        level,
                        title: paragraph.text().replace(desk_model::FIELD_CHARACTER, ""),
                        href: format!("page{}.xhtml", page + 1),
                    });
                }
            }
        }
        if self.nav.is_empty() {
            self.nav.push(NavEntry {
                level: 0,
                title,
                href: format!("page{}.xhtml", skip + 1),
            });
        }
    }

    /// The cover page and its picture.
    fn cover_page(&mut self) -> Option<Item> {
        let data = match &self.options.cover {
            EpubCover::None => return None,
            EpubCover::Image(data) => data.clone(),
            EpubCover::FirstPage => self.extras.pages.first()?.clone(),
        };
        let (extension, media_type) = if data.starts_with(b"\x89PNG") {
            ("png", "image/png")
        } else if data.starts_with(&[0xFF, 0xD8]) {
            ("jpg", "image/jpeg")
        } else if data.starts_with(b"<?xml") || data.starts_with(b"<svg") {
            ("svg", "image/svg+xml")
        } else {
            return None;
        };
        let path = format!("images/cover.{extension}");
        self.items.push(Item {
            path: path.clone(),
            media_type,
            properties: "cover-image",
            data,
            spine: false,
        });
        self.cover = Some(path.clone());
        let title = self.title();
        let head = if self.options.layout == EpubLayout::Fixed {
            let (w, h) = self.page_size(0);
            format!("<meta name=\"viewport\" content=\"width={w}, height={h}\"/>\n")
        } else {
            String::new()
        };
        let body = format!(
            "<section epub:type=\"cover\"><img src=\"../{}\" alt=\"{}\" style=\"max-width:100%;max-height:100%\"/></section>\n",
            escape(&path),
            escape(&title)
        );
        Some(Item {
            path: "text/cover.xhtml".to_owned(),
            media_type: "application/xhtml+xml",
            properties: "",
            data: self.xhtml(&title, &head, &body),
            spine: true,
        })
    }

    /// The navigation document, from the entries in order: a list in a
    /// list for each level deeper, a level at a time.
    fn navigation(&self) -> Vec<u8> {
        let mut body =
            String::from("<nav epub:type=\"toc\" id=\"toc\">\n<h1>Contents</h1>\n<ol>\n");
        // For each list open, whether its last item is still open.
        let mut open: Vec<bool> = vec![false];
        for entry in &self.nav {
            let depth = open.len() - 1;
            // A level deeper than one below the last goes one below it.
            let level = if open.last() == Some(&true) {
                entry.level.min(depth + 1)
            } else {
                entry.level.min(depth)
            };
            if level > depth {
                body.push_str("\n<ol>\n");
                open.push(false);
            }
            while open.len() - 1 > level {
                if open.pop() == Some(true) {
                    body.push_str("</li>\n");
                }
                body.push_str("</ol>\n");
            }
            if open.last() == Some(&true) {
                body.push_str("</li>\n");
            }
            let title = if entry.title.trim().is_empty() {
                "\u{2014}".to_owned()
            } else {
                entry.title.trim().to_owned()
            };
            let _ = write!(
                body,
                "<li><a href=\"{}\">{}</a>",
                escape(&format!("text/{}", entry.href)),
                escape(&title)
            );
            if let Some(last) = open.last_mut() {
                *last = true;
            }
        }
        while let Some(item) = open.pop() {
            if item {
                body.push_str("</li>\n");
            }
            body.push_str("</ol>\n");
        }
        body.push_str("</nav>\n");
        let title = self.title();
        self.xhtml(&title, "", &body)
    }

    /// The package: the `mimetype` first and stored, the container, the
    /// package document and the files of the book.
    fn package(mut self) -> Result<Vec<u8>, FilterError> {
        let cover = self.cover_page();
        let nav = self.navigation();
        let title = self.title();
        let author = if self.options.author.trim().is_empty() {
            self.document.metadata().author.trim().to_owned()
        } else {
            self.options.author.trim().to_owned()
        };
        let fixed = self.options.layout == EpubLayout::Fixed;
        let mut items = Vec::new();
        if let Some(cover) = cover {
            items.push(cover);
        }
        items.push(Item {
            path: "nav.xhtml".to_owned(),
            media_type: "application/xhtml+xml",
            properties: "nav",
            data: nav,
            spine: false,
        });
        items.append(&mut self.items);
        let mut opf = String::new();
        let _ = write!(
            opf,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book-id\" xml:lang=\"{lang}\"{prefix}>\n\
             <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
             <dc:identifier id=\"book-id\">urn:uuid:{uuid}</dc:identifier>\n\
             <dc:title>{title}</dc:title>\n\
             <dc:language>{lang}</dc:language>\n",
            lang = escape(&self.language),
            prefix = if fixed {
                " prefix=\"rendition: http://www.idpf.org/vocab/rendition/#\""
            } else {
                ""
            },
            uuid = uuid(&title, self.extras.modified, &items),
            title = escape(&title),
        );
        if !author.is_empty() {
            let _ = writeln!(opf, "<dc:creator>{}</dc:creator>", escape(&author));
        }
        if !self.options.category.trim().is_empty() {
            let _ = writeln!(
                opf,
                "<dc:subject>{}</dc:subject>",
                escape(self.options.category.trim())
            );
        }
        let _ = writeln!(
            opf,
            "<meta property=\"dcterms:modified\">{}</meta>",
            escape(self.extras.modified)
        );
        if fixed {
            let _ = writeln!(
                opf,
                "<meta property=\"rendition:layout\">pre-paginated</meta>\n\
                 <meta property=\"rendition:spread\">{}</meta>",
                if self.options.two_pages {
                    "both"
                } else {
                    "none"
                }
            );
        }
        opf.push_str("</metadata>\n<manifest>\n");
        let ids: Vec<String> = (0..items.len()).map(|n| format!("item{}", n + 1)).collect();
        for (item, id) in items.iter().zip(&ids) {
            let mut properties: Vec<&str> = Vec::new();
            if !item.properties.is_empty() {
                properties.push(item.properties);
            }
            if item.media_type == "application/xhtml+xml"
                && String::from_utf8_lossy(&item.data).contains("<svg")
            {
                properties.push("svg");
            }
            let _ = write!(
                opf,
                "<item id=\"{id}\" href=\"{}\" media-type=\"{}\"",
                escape(&item.path),
                item.media_type
            );
            if !properties.is_empty() {
                let _ = write!(opf, " properties=\"{}\"", properties.join(" "));
            }
            opf.push_str("/>\n");
        }
        // A book of vertical text goes from page to page from right to
        // left (W071).
        opf.push_str(if self.document.page_setup().turns_text() {
            "</manifest>\n<spine page-progression-direction=\"rtl\">\n"
        } else {
            "</manifest>\n<spine>\n"
        });
        for (item, id) in items.iter().zip(&ids) {
            if item.spine {
                let _ = writeln!(opf, "<itemref idref=\"{id}\"/>");
            }
        }
        opf.push_str("</spine>\n</package>\n");

        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let fail = |e: zip::result::ZipError| FilterError::Write(e.to_string());
        let io = |e: std::io::Error| FilterError::Write(e.to_string());
        zip.start_file("mimetype", stored).map_err(fail)?;
        zip.write_all(EPUB_MEDIA_TYPE.as_bytes()).map_err(io)?;
        zip.start_file("META-INF/container.xml", deflated)
            .map_err(fail)?;
        zip.write_all(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
              <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
              <rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles>\n\
              </container>\n",
        )
        .map_err(io)?;
        zip.start_file("OEBPS/content.opf", deflated)
            .map_err(fail)?;
        zip.write_all(opf.as_bytes()).map_err(io)?;
        for item in &items {
            let compressed = !matches!(item.media_type, "image/png" | "image/jpeg");
            zip.start_file(
                format!("OEBPS/{}", item.path),
                if compressed { deflated } else { stored },
            )
            .map_err(fail)?;
            zip.write_all(&item.data).map_err(io)?;
        }
        Ok(zip.finish().map_err(fail)?.into_inner())
    }
}

/// The identifier of a bookmark in XHTML.
fn bookmark_id(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("b-{clean}")
}

/// The first words of the text of a chapter, for its entry in a table of
/// contents of chapters.
fn first_words(xhtml: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in xhtml.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !text.ends_with(' ') && !text.is_empty() {
                    text.push(' ');
                }
            }
            c if !in_tag => text.push(c),
            _ => {}
        }
        if text.trim().chars().count() > 60 {
            break;
        }
    }
    let text = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut words: String = text.chars().take(60).collect();
    if text.chars().count() > 60 {
        words.push('…');
    }
    words
}

/// An identifier of the book, the same for the same book made at the same
/// time, in the form of a UUID of version 4.
fn uuid(title: &str, modified: &str, items: &[Item]) -> String {
    use std::hash::{Hash, Hasher};
    let mut halves = [0u64; 2];
    for (n, half) in halves.iter_mut().enumerate() {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        n.hash(&mut hasher);
        title.hash(&mut hasher);
        modified.hash(&mut hasher);
        for item in items {
            item.path.hash(&mut hasher);
            item.data.len().hash(&mut hasher);
        }
        *half = hasher.finish();
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&halves[0].to_be_bytes());
    bytes[8..].copy_from_slice(&halves[1].to_be_bytes());
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

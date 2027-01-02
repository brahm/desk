// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Reading a text document from its XML streams.

use std::collections::HashMap;

use crate::PageFill;
use crate::budget::MAX_MASTER_BYTES;
use crate::error::OdfError;
use crate::ns::{
    CONFIG, DC, DESK, DRAW, FO, LOEXT, META, OFFICE, STYLE, SVG, TABLE, TEXT, XLINK, XML,
};
use crate::text::{
    Annotation, Background, Border, BorderLine, Break, ChangeKind, ChangedRegion, Column, Columns,
    DropCap, DropCapBackground, Family, Field, HeaderFooter, HeaderFooterStyle, LINE_BREAK,
    LeaderStyle, Line, LineColor, LineHeight, ListLabel, ListLevelStyle, ListMember, ListStyle,
    MasterPage, Meta, Note, NotesConfiguration, PageLayout, Paragraph, ParagraphProperties,
    Properties, STANDARD, SectionStart, SectionStyle, Span, Style, StyleShortcut, TabStop, TabType,
    TextAlign, TextDocument, TextPosition, TextProperties, TextSettings, TextShadow, TextTransform,
    TocLevel, Weight, WritingMode, master_page_of,
};
use crate::units::{Color, Length, parse_percent};
use crate::xml::{self, Element, Node};

/// How many spaces one `text:s` may stand for.
const MAX_SPACES: usize = 1024;

/// The most bytes of the name of a font, with its features, as each text has
/// its own copy.
const MAX_FONT: usize = 1024;

/// Reads a text document from the content, styles and meta streams.
/// `styles` and `meta` may be missing.
pub fn read_streams(
    content: &str,
    styles: Option<&str>,
    meta: Option<&str>,
) -> Result<TextDocument, OdfError> {
    crate::budget::start_document();
    let content = xml::parse(content)?;
    if !content.name.is(OFFICE, "document-content") {
        return Err(OdfError::Malformed(
            "content.xml is not office:document-content".into(),
        ));
    }
    let styles = styles.map(xml::parse).transpose()?;
    let meta = meta.map(xml::parse).transpose()?;

    let reader = Reader::new(styles.iter().chain([&content]));

    let mut document = TextDocument::default();
    let mut of_cells = TextProperties::default();
    if let Some(styles) = &styles {
        if let Some(common) = styles.child(OFFICE, "styles") {
            for element in common.elements() {
                if element.name.is(STYLE, "default-style")
                    && element.attr(STYLE, "family") == Some("paragraph")
                {
                    document.default_style = reader.properties(element);
                } else if element.name.is(STYLE, "default-style")
                    && element.attr(STYLE, "family") == Some("table-cell")
                {
                    of_cells = reader.properties(element).text;
                } else if let Some(style) = reader.style(element) {
                    document.styles.push(style);
                } else if let Some(list) = reader.list_style(element) {
                    document.list_styles.push(list);
                } else if let Some(data) = crate::data_style::read(element) {
                    document.common_data_styles.push(data);
                } else if let Some(section) = section_style(element) {
                    document.section_styles.push(section);
                } else if let Some(gradient) = crate::draw::gradient(element) {
                    document.gradients.push(gradient);
                } else if let Some(marker) = crate::draw::marker(element) {
                    document.markers.push(marker);
                } else if let Some(dash) = crate::draw::stroke_dash(element) {
                    document.stroke_dashes.push(dash);
                } else if let Some(image) = crate::draw::fill_image(element) {
                    document.fill_images.push(image);
                } else if let Some(template) = crate::table::table_template(element) {
                    document.table_templates.push(template);
                } else if element.name.is(TEXT, "notes-configuration") {
                    let attr = |ns, name| element.attr(ns, name).map(str::to_owned);
                    document.notes_configuration.push(NotesConfiguration {
                        class: attr(TEXT, "note-class").unwrap_or_else(|| "footnote".into()),
                        num_format: attr(STYLE, "num-format"),
                        start_numbering_at: attr(TEXT, "start-numbering-at"),
                        footnotes_position: attr(TEXT, "footnotes-position"),
                    });
                }
            }
        }
        // The spreadsheets of LibreOffice name their language only there.
        let text = &mut document.default_style.text;
        if text.language.is_none() {
            text.language = of_cells.language;
            text.script = of_cells.script;
            text.country = of_cells.country;
        }
        if let Some(automatic) = styles.child(OFFICE, "automatic-styles") {
            document
                .master_styles
                .extend(automatic.elements().filter_map(|e| reader.style(e)));
            document
                .master_list_styles
                .extend(automatic.elements().filter_map(|e| reader.list_style(e)));
            document
                .master_data_styles
                .extend(automatic.elements().filter_map(crate::data_style::read));
        }
    }
    if let Some(automatic) = content.child(OFFICE, "automatic-styles") {
        document
            .automatic_styles
            .extend(automatic.elements().filter_map(|e| reader.style(e)));
        document
            .automatic_list_styles
            .extend(automatic.elements().filter_map(|e| reader.list_style(e)));
        document
            .data_styles
            .extend(automatic.elements().filter_map(crate::data_style::read));
        document
            .section_styles
            .extend(automatic.elements().filter_map(section_style));
    }
    if let Some(text) = content
        .child(OFFICE, "body")
        .and_then(|body| body.child(OFFICE, "text"))
    {
        collect_paragraphs(
            text,
            None,
            None,
            &mut document.body,
            &mut document.page_objects,
        );
        document.toc_levels = toc_levels(text);
        if let Some(templates) = text.child(DESK, "page-templates") {
            document.page_templates = read_page_templates(templates);
        }
        if let Some(tracked) = text.child(TEXT, "tracked-changes") {
            document.track_changes = tracked.attr(TEXT, "track-changes") != Some("false");
            document.tracked_changes = tracked
                .children_named(TEXT, "changed-region")
                .filter_map(changed_region)
                .collect();
        }
        // Insertions and deletions whose marks the reader of the
        // document does not find are counted there, as left out.
        left_out(text, true, &mut document.skipped);
    }
    if let Some(styles) = &styles {
        read_masters(styles, &mut document);
    }
    if let Some(presentation) = content
        .child(OFFICE, "body")
        .and_then(|body| body.child(OFFICE, "presentation"))
    {
        let hidden = content
            .child(OFFICE, "automatic-styles")
            .map(crate::slides::hidden_styles)
            .unwrap_or_default();
        let (slides, left_out) =
            crate::slides::read_presentation(presentation, &|style| hidden.contains(style), &flow);
        document.slides = Some(slides);
        if left_out > 0 {
            document.skipped.push(("page".to_owned(), left_out));
        }
    }
    if let Some(spreadsheet) = content
        .child(OFFICE, "body")
        .and_then(|body| body.child(OFFICE, "spreadsheet"))
    {
        let (sheets, ranges, left_out) = crate::sheet::read_spreadsheet(spreadsheet, &flow);
        document.sheets = Some(sheets);
        document.named_ranges = ranges;
        document.validations = crate::validation::read_validations(spreadsheet);
        for (element, count) in [("table", left_out.sheets), ("table-row", left_out.rows)] {
            if count > 0 {
                document.skipped.push((element.to_owned(), count));
            }
        }
    }
    if let Some(masters) = styles
        .as_ref()
        .and_then(|s| s.child(OFFICE, "master-styles"))
    {
        left_out(masters, true, &mut document.skipped);
    }
    if let Some(meta) = meta.as_ref().and_then(|m| m.child(OFFICE, "meta")) {
        document.meta = read_meta(meta);
    }
    Ok(document)
}

/// The page templates of a page layout document (W095,
/// odf-extensions.md): the `desk:page-template`s of `desk:page-templates`,
/// with the pages from 1 that come from each, the first of a name kept.
fn read_page_templates(e: &Element) -> Vec<crate::PageTemplate> {
    let mut out: Vec<crate::PageTemplate> = Vec::new();
    for template in e.children_named(DESK, "page-template").take(1_000) {
        let Some(name) = template
            .attr(DESK, "name")
            .map(|n| n.chars().take(crate::draw::MAX_NAME).collect::<String>())
            .filter(|n| !n.trim().is_empty())
        else {
            continue;
        };
        if out.iter().any(|t| t.name == name) {
            continue;
        }
        let pages = template
            .attr(DESK, "pages")
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .filter(|n| (1..=10_000).contains(n))
            .take(10_000)
            .collect();
        let objects = template
            .elements()
            .filter_map(|o| crate::draw::draw_object(o, &flow))
            .collect();
        // What fills its pages (B-091).
        let background = template
            .child(STYLE, "drawing-page-properties")
            .and_then(page_fill);
        // Its guides, each as in the settings of the document (OBJ-28).
        let words: Vec<&str> = template
            .attr(DESK, "guides")
            .unwrap_or_default()
            .split_whitespace()
            .take(400)
            .collect();
        let guides = words.chunks(2).map(|g| g.join(" ")).collect();
        out.push(crate::PageTemplate {
            name,
            pages,
            objects,
            background,
            guides,
        });
    }
    out
}

/// The levels of the first table of contents of a body that lists
/// paragraph styles: each style it lists, with the template of its
/// entries at the same level.
fn toc_levels(body: &Element) -> Vec<TocLevel> {
    let mut source = None;
    visit(body, &mut |e| {
        if source.is_none() && e.name.is(TEXT, "table-of-content-source") {
            source = Some(e.clone());
        }
    });
    let Some(source) = source else {
        return Vec::new();
    };
    let level = |e: &Element| {
        e.attr(TEXT, "outline-level")
            .and_then(|l| l.trim().parse::<u8>().ok())
    };
    let mut out = Vec::new();
    for styles in source.children_named(TEXT, "index-source-styles") {
        let template = source
            .children_named(TEXT, "table-of-content-entry-template")
            .find(|t| level(t) == level(styles));
        for style in styles.children_named(TEXT, "index-source-style") {
            let Some(name) = style.attr(TEXT, "style-name") else {
                continue;
            };
            out.push(TocLevel {
                style: name.to_owned(),
                entry: template
                    .and_then(|t| t.attr(TEXT, "style-name"))
                    .unwrap_or_default()
                    .to_owned(),
                page_number: template
                    .is_some_and(|t| t.child(TEXT, "index-entry-page-number").is_some()),
                link: template.is_some_and(|t| t.child(TEXT, "index-entry-link-start").is_some()),
            });
        }
    }
    out
}

pub(crate) struct Reader {
    /// Font face names and their families.
    fonts: HashMap<String, String>,
}

impl Reader {
    /// A reader that knows the font faces of the streams of a document.
    pub(crate) fn new<'a>(roots: impl IntoIterator<Item = &'a Element>) -> Self {
        let mut fonts = HashMap::new();
        for root in roots {
            if let Some(decls) = root.child(OFFICE, "font-face-decls") {
                for face in decls.children_named(STYLE, "font-face") {
                    if let (Some(name), Some(family)) =
                        (face.attr(STYLE, "name"), face.attr(SVG, "font-family"))
                    {
                        fonts.insert(name.to_owned(), unquote(family));
                    }
                }
            }
        }
        Self { fonts }
    }
}

impl Reader {
    fn style(&self, element: &Element) -> Option<Style> {
        if !element.name.is(STYLE, "style") {
            return None;
        }
        let family = match element.attr(STYLE, "family")? {
            "paragraph" => Family::Paragraph,
            "text" => Family::Text,
            "graphic" => Family::Graphic,
            "table" => Family::Table,
            "table-column" => Family::TableColumn,
            "table-row" => Family::TableRow,
            "table-cell" => Family::TableCell,
            _ => return None,
        };
        let mut properties = self.properties(element);
        properties.table.data_style = element.attr(STYLE, "data-style-name").map(str::to_owned);
        if family == Family::TableCell {
            properties.table.maps = crate::table::read_maps(element);
        }
        Some(Style {
            name: element.attr(STYLE, "name")?.to_owned(),
            display_name: element.attr(STYLE, "display-name").map(str::to_owned),
            family,
            parent: element.attr(STYLE, "parent-style-name").map(str::to_owned),
            next: element.attr(STYLE, "next-style-name").map(str::to_owned),
            list_style: element.attr(STYLE, "list-style-name").map(str::to_owned),
            master_page: element.attr(STYLE, "master-page-name").map(str::to_owned),
            properties,
        })
    }

    /// A list style and its levels.
    fn list_style(&self, element: &Element) -> Option<ListStyle> {
        if !element.name.is(TEXT, "list-style") {
            return None;
        }
        let levels = element
            .elements()
            .filter_map(|e| {
                let level = e
                    .attr(TEXT, "level")
                    .and_then(|l| l.trim().parse::<u8>().ok())
                    .filter(|l| (1..=10).contains(l))?;
                let label = if e.name.is(TEXT, "list-level-style-bullet") {
                    ListLabel::Bullet(e.attr(TEXT, "bullet-char")?.chars().next()?)
                } else if e.name.is(TEXT, "list-level-style-number") {
                    let text =
                        |ns: &str, name: &str| e.attr(ns, name).unwrap_or_default().to_owned();
                    ListLabel::Number {
                        format: text(STYLE, "num-format"),
                        prefix: text(STYLE, "num-prefix"),
                        suffix: text(STYLE, "num-suffix"),
                        display_levels: e
                            .attr(TEXT, "display-levels")
                            .and_then(|l| l.trim().parse().ok())
                            .or_else(|| (e.attr(DESK, "tiered") == Some("true")).then_some(2))
                            .unwrap_or(1),
                        start: e
                            .attr(TEXT, "start-value")
                            .and_then(|l| l.trim().parse().ok())
                            .unwrap_or(1),
                    }
                } else if e.name.is(TEXT, "list-level-style-image") {
                    let properties = e.child(STYLE, "list-level-properties");
                    ListLabel::Image {
                        href: e.attr(XLINK, "href")?.to_owned(),
                        width: properties.and_then(|p| length(p, FO, "width")),
                        height: properties.and_then(|p| length(p, FO, "height")),
                        raise: length(e, DESK, "raise"),
                    }
                } else {
                    return None;
                };
                let properties = e.child(STYLE, "list-level-properties");
                let get = |name: &str| properties.and_then(|p| length(p, TEXT, name));
                let mut space_before = get("space-before");
                let mut min_label_width = get("min-label-width");
                let mut followed_by = None;
                // The label alignment mode of LibreOffice: the text at the
                // margin, the label at the margin plus the text indent.
                if let Some(alignment) =
                    properties.and_then(|p| p.child(STYLE, "list-level-label-alignment"))
                {
                    let margin = length(alignment, FO, "margin-left").unwrap_or(Length(0.0));
                    let indent = length(alignment, FO, "text-indent").unwrap_or(Length(0.0));
                    space_before = Some(Length(margin.0 + indent.0));
                    min_label_width = Some(Length(-indent.0));
                    followed_by = alignment.attr(TEXT, "label-followed-by").map(str::to_owned);
                }
                Some(ListLevelStyle {
                    level,
                    label,
                    space_before,
                    min_label_width,
                    followed_by,
                    relative_size: e
                        .attr(TEXT, "bullet-relative-size")
                        .or_else(|| e.attr(DESK, "relative-size"))
                        .and_then(parse_percent),
                    text: e
                        .child(STYLE, "text-properties")
                        .map(|t| self.text_properties(t))
                        .unwrap_or_default(),
                })
            })
            .collect();
        Some(ListStyle {
            name: element.attr(STYLE, "name")?.to_owned(),
            display_name: element.attr(STYLE, "display-name").map(str::to_owned),
            levels,
        })
    }

    pub(crate) fn properties(&self, element: &Element) -> Properties {
        Properties {
            paragraph: element
                .child(STYLE, "paragraph-properties")
                .map(paragraph_properties)
                .unwrap_or_default(),
            text: element
                .child(STYLE, "text-properties")
                .map(|e| self.text_properties(e))
                .unwrap_or_default(),
            graphic: element
                .child(STYLE, "graphic-properties")
                .map(crate::draw::graphic_properties)
                .unwrap_or_default(),
            table: crate::table::table_properties(element, &border),
        }
    }

    fn text_properties(&self, e: &Element) -> TextProperties {
        let font_family = e
            .attr(STYLE, "font-name")
            .and_then(|name| {
                self.fonts
                    .get(name)
                    .cloned()
                    .or_else(|| Some(name.to_owned()))
            })
            .or_else(|| e.attr(FO, "font-family").map(unquote))
            .map(|mut name| {
                name.truncate(name.floor_char_boundary(MAX_FONT));
                name
            });
        let size = e.attr(FO, "font-size");
        let (position, position_scale) = e
            .attr(STYLE, "text-position")
            .map(text_position)
            .unwrap_or((None, None));
        TextProperties {
            font_family,
            font_size: size.and_then(Length::parse),
            font_size_percent: size.and_then(parse_percent),
            font_weight: e.attr(FO, "font-weight").and_then(|w| match w {
                "normal" => Some(400),
                "bold" => Some(700),
                _ => w.parse().ok(),
            }),
            italic: e.attr(FO, "font-style").map(|s| s != "normal"),
            underline: line(e, "underline"),
            line_through: line(e, "line-through"),
            underline_color: e.attr(STYLE, "text-underline-color").and_then(|c| {
                if c == "font-color" {
                    Some(LineColor::FontColor)
                } else {
                    Color::parse(c).map(LineColor::Color)
                }
            }),
            line_through_color: e.attr(STYLE, "text-line-through-color").and_then(|c| {
                if c == "font-color" {
                    Some(LineColor::FontColor)
                } else {
                    Color::parse(c).map(LineColor::Color)
                }
            }),
            color: e.attr(FO, "color").and_then(Color::parse),
            position,
            position_scale,
            transform: e.attr(FO, "text-transform").and_then(|t| match t {
                "none" => Some(TextTransform::None),
                "uppercase" => Some(TextTransform::Uppercase),
                "lowercase" => Some(TextTransform::Lowercase),
                "capitalize" => Some(TextTransform::Capitalize),
                _ => None,
            }),
            small_caps: e.attr(FO, "font-variant").map(|v| v == "small-caps"),
            language: e.attr(FO, "language").map(str::to_owned),
            country: e.attr(FO, "country").map(str::to_owned),
            script: e.attr(FO, "script").map(str::to_owned),
            letter_spacing: e.attr(FO, "letter-spacing").and_then(|v| {
                if v == "normal" {
                    Some(Length(0.0))
                } else {
                    Length::parse(v)
                }
            }),
            outline: e.attr(STYLE, "text-outline").map(|v| v == "true"),
            outline_line: e.attr(DESK, "text-outline").map(str::to_owned),
            shadow: e.attr(FO, "text-shadow").and_then(text_shadow),
            emphasis: e.attr(STYLE, "text-emphasize").map(str::to_owned),
            background: e.attr(FO, "background-color").and_then(background),
            hyphenate: e.attr(FO, "hyphenate").map(|v| v == "true"),
            hidden: e.attr(TEXT, "display") == Some("none"),
            desk_hyphenate: e.attr(DESK, "hyphenate").map(|v| v == "true"),
            shadow_opacity: e
                .attr(DESK, "shadow-opacity")
                .and_then(parse_percent)
                .map(|p| p.clamp(0.0, 100.0)),
            tracking: e
                .attr(DESK, "tracking")
                .and_then(|v| v.trim().parse::<i32>().ok())
                .map(|t| t.clamp(-1000, 10_000)),
            title_case: e.attr(DESK, "title-case").map(|v| v == "true"),
            fill: e.attr(DESK, "text-fill").map(str::to_owned),
            fill_gradient_name: e.attr(DESK, "text-fill-gradient-name").map(str::to_owned),
            fill_image_name: e.attr(DESK, "text-fill-image-name").map(str::to_owned),
            fill_image_mode: e.attr(DESK, "text-fill-image-mode").map(str::to_owned),
            fill_image_scale: e
                .attr(DESK, "text-fill-image-scale")
                .and_then(parse_percent),
            fill_tint: e.attr(DESK, "text-fill-tint").and_then(Color::parse),
            fill_tint_opacity: e
                .attr(DESK, "text-fill-tint-opacity")
                .and_then(parse_percent)
                .map(|p| p.clamp(0.0, 100.0)),
            fill_page: e.attr(DESK, "text-fill-page").map(|v| v == "true"),
        }
    }
}

/// `fo:text-shadow`: `none`, or the first shadow of a CSS list, whose
/// color may come first or last.
fn text_shadow(value: &str) -> Option<TextShadow> {
    let value = value.trim();
    if value == "none" {
        return Some(TextShadow::None);
    }
    let first = value.split(',').next()?;
    let mut lengths = Vec::new();
    let mut color = None;
    for part in first.split_whitespace() {
        if let Some(c) = Color::parse(part) {
            color = Some(c);
        } else {
            lengths.push(Length::parse(part)?);
        }
    }
    match lengths[..] {
        [dx, dy] => Some(TextShadow::Shadow {
            dx,
            dy,
            blur: None,
            color,
        }),
        [dx, dy, blur, ..] => Some(TextShadow::Shadow {
            dx,
            dy,
            blur: Some(blur),
            color,
        }),
        _ => None,
    }
}

/// `fo:background-color`.
fn background(value: &str) -> Option<Background> {
    if value.trim() == "transparent" {
        Some(Background::Transparent)
    } else {
        Color::parse(value).map(Background::Color)
    }
}

/// A side of `fo:border`: a width, a style and a color, in any order, or
/// `none`.
fn border(value: &str) -> Option<Border> {
    let mut width = None;
    let mut style = None;
    let mut color = None;
    for part in value.split_whitespace() {
        match part {
            "none" | "hidden" => return Some(Border::None),
            "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => {
                style = Some(BorderLine::Solid)
            }
            "dashed" => style = Some(BorderLine::Dashed),
            "dotted" => style = Some(BorderLine::Dotted),
            "thin" => width = Some(Length(0.75)),
            "medium" => width = Some(Length(1.5)),
            "thick" => width = Some(Length(3.0)),
            _ => {
                if let Some(c) = Color::parse(part) {
                    color = Some(c);
                } else if let Some(l) = Length::parse(part) {
                    width = Some(l);
                }
            }
        }
    }
    let style = style?;
    let width = width.unwrap_or(Length(1.5));
    if width.0 <= 0.0 {
        return Some(Border::None);
    }
    Some(Border::Line {
        width,
        style,
        color: color.unwrap_or(Color { r: 0, g: 0, b: 0 }),
    })
}

/// The first family of a CSS font family list, as `svg:font-family` and
/// `fo:font-family` hold: a quoted string, with backslash escapes, or
/// the words up to the first comma.
fn unquote(families: &str) -> String {
    let families = families.trim_start();
    let mut chars = families.chars();
    match chars.next() {
        Some(quote @ ('\'' | '"')) => {
            let mut family = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => family.extend(chars.next()),
                    c if c == quote => break,
                    c => family.push(c),
                }
            }
            family
        }
        _ => families
            .split(',')
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A line under or through text, from its style and type attributes.
fn line(e: &Element, which: &str) -> Option<Line> {
    let style = e.attr(STYLE, &format!("text-{which}-style"));
    let kind = e.attr(STYLE, &format!("text-{which}-type"));
    if style.is_none() && kind.is_none() {
        return None;
    }
    Some(match (style, kind) {
        (Some("none"), _) | (_, Some("none")) => Line::None,
        (_, Some("double")) => Line::Double,
        _ => Line::Single,
    })
}

fn text_position(value: &str) -> (Option<TextPosition>, Option<f64>) {
    let mut parts = value.split_whitespace();
    let position = parts.next().and_then(|p| match p {
        "super" => Some(TextPosition::Super),
        "sub" => Some(TextPosition::Sub),
        _ => parse_percent(p).map(TextPosition::Percent),
    });
    // A scale means nothing without a position.
    let scale = position.and(parts.next().and_then(parse_percent));
    (position, scale)
}

/// `fo:break-before` of the properties of a paragraph or of a table.
pub(crate) fn break_before(e: &Element) -> Option<Break> {
    match e.attr(FO, "break-before")? {
        "auto" => Some(Break::Auto),
        "page" => Some(Break::Page),
        "column" => Some(Break::Column),
        _ => None,
    }
}

/// `style:page-number` of the properties of a paragraph or of a table.
pub(crate) fn page_number(e: &Element) -> Option<Option<u32>> {
    match e.attr(STYLE, "page-number")?.trim() {
        "auto" => Some(None),
        number => number.parse().ok().map(Some),
    }
}

fn length(e: &Element, ns: &str, name: &str) -> Option<Length> {
    e.attr(ns, name).and_then(Length::parse)
}

fn paragraph_properties(e: &Element) -> ParagraphProperties {
    let always = |name: &str| e.attr(FO, name).map(|v| v == "always");
    // A side of a property with sides, such as `fo:border-top`, which
    // takes the place of the property for all sides.
    let side = |name: &str, which: &str| {
        e.attr(FO, &format!("{name}-{which}"))
            .or_else(|| e.attr(FO, name))
    };
    ParagraphProperties {
        align: e.attr(FO, "text-align").and_then(|a| match a {
            "start" => Some(TextAlign::Start),
            "left" => Some(TextAlign::Left),
            "center" => Some(TextAlign::Center),
            "end" => Some(TextAlign::End),
            "right" => Some(TextAlign::Right),
            "justify" => Some(TextAlign::Justify),
            _ => None,
        }),
        writing_mode: e.attr(STYLE, "writing-mode").and_then(WritingMode::parse),
        line_height: e.attr(FO, "line-height").and_then(|h| {
            if h == "normal" {
                Some(LineHeight::Normal)
            } else if let Some(percent) = parse_percent(h) {
                Some(LineHeight::Percent(percent))
            } else {
                Length::parse(h).map(LineHeight::Exactly)
            }
        }),
        line_height_at_least: length(e, STYLE, "line-height-at-least"),
        line_spacing: length(e, STYLE, "line-spacing"),
        margin_top: length(e, FO, "margin-top"),
        margin_bottom: length(e, FO, "margin-bottom"),
        margin_left: length(e, FO, "margin-left"),
        margin_right: length(e, FO, "margin-right"),
        text_indent: length(e, FO, "text-indent"),
        break_before: break_before(e),
        page_number: page_number(e),
        keep_with_next: always("keep-with-next"),
        keep_together: always("keep-together"),
        widows: e.attr(FO, "widows").and_then(|v| v.parse().ok()),
        orphans: e.attr(FO, "orphans").and_then(|v| v.parse().ok()),
        tab_stops: e.child(STYLE, "tab-stops").map(|stops| {
            stops
                .children_named(STYLE, "tab-stop")
                .filter_map(tab_stop)
                .collect()
        }),
        tab_stop_distance: length(e, STYLE, "tab-stop-distance"),
        background: e.attr(FO, "background-color").and_then(background),
        border_top: side("border", "top").and_then(border),
        border_bottom: side("border", "bottom").and_then(border),
        border_left: side("border", "left").and_then(border),
        border_right: side("border", "right").and_then(border),
        padding_top: side("padding", "top").and_then(Length::parse),
        padding_bottom: side("padding", "bottom").and_then(Length::parse),
        padding_left: side("padding", "left").and_then(Length::parse),
        padding_right: side("padding", "right").and_then(Length::parse),
        border_rounded: e.attr(DESK, "border-rounded").map(|v| v == "true"),
        align_auto: e.attr(DESK, "text-align") == Some("auto"),
        drop_cap: e.child(STYLE, "drop-cap").map(|d| DropCap {
            length: match d.attr(STYLE, "length") {
                Some("word") => 0,
                Some(n) => n.trim().parse().unwrap_or(1),
                None => 1,
            },
            lines: d
                .attr(STYLE, "lines")
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(1),
            distance: length(d, STYLE, "distance"),
            // The extensions of the drop cap (docs/odf-extensions.md).
            raised: d
                .attr(DESK, "drop-cap-raised")
                .and_then(|n| n.trim().parse().ok()),
            follow_shape: d.attr(DESK, "drop-cap-wrap").and_then(|w| match w {
                "shape" => Some(true),
                "rectangle" => Some(false),
                _ => None,
            }),
            // A percent of the width of the characters; true and false,
            // as Desk wrote it before, are 100 % and 0 %.
            outdent: d.attr(DESK, "drop-cap-outdent").and_then(|v| match v {
                "true" => Some(100),
                "false" => Some(0),
                _ => v.trim().trim_end_matches('%').trim().parse().ok(),
            }),
            background: d
                .attr(DESK, "drop-cap-fill")
                .and_then(Color::parse)
                .map(|fill| {
                    let percent = |name: &str| {
                        d.attr(DESK, name)
                            .and_then(|v| v.trim().trim_end_matches('%').parse().ok())
                    };
                    DropCapBackground {
                        fill,
                        border_width: length(d, DESK, "drop-cap-border-width"),
                        border_color: d.attr(DESK, "drop-cap-border-color").and_then(Color::parse),
                        border_style: d
                            .attr(DESK, "drop-cap-border-style")
                            .map(|v| v.trim().to_owned())
                            .filter(|v| !v.is_empty()),
                        scale: percent("drop-cap-scale"),
                        radius: percent("drop-cap-radius"),
                    }
                }),
        }),
    }
}

fn tab_stop(e: &Element) -> Option<TabStop> {
    let first_char = |name: &str| e.attr(STYLE, name).and_then(|v| v.chars().next());
    Some(TabStop {
        position: length(e, STYLE, "position")?,
        kind: match e.attr(STYLE, "type") {
            Some("center") => TabType::Center,
            Some("right") => TabType::Right,
            Some("char") => TabType::Char,
            _ => TabType::Left,
        },
        char: first_char("char"),
        leader_style: match e.attr(STYLE, "leader-style") {
            Some("solid") => LeaderStyle::Solid,
            Some("dotted") => LeaderStyle::Dotted,
            Some("dash" | "long-dash" | "dot-dash" | "dot-dot-dash" | "wave") => LeaderStyle::Dash,
            _ => LeaderStyle::None,
        },
        leader_text: first_char("leader-text").filter(|c| *c != ' '),
    })
}

/// Reads a boolean configuration item from the settings stream, if it is
/// there.
pub(crate) fn config_bool(settings: &str, name: &str) -> Option<bool> {
    let root = xml::parse(settings).ok()?;
    let mut found = None;
    visit(&root, &mut |e| {
        if e.name.is(CONFIG, "config-item") && e.attr(CONFIG, "name") == Some(name) {
            found = Some(e.text().trim() == "true");
        }
    });
    found
}

/// Reads `TabsRelativeToIndent` from the settings stream, if it is there.
pub(crate) fn tabs_relative_to_indent(settings: &str) -> Option<bool> {
    config_bool(settings, "TabsRelativeToIndent")
}

/// Reads the settings of the text that Desk keeps in the settings stream.
pub(crate) fn text_settings(settings: &str) -> TextSettings {
    let Ok(root) = xml::parse(settings) else {
        return TextSettings::default();
    };
    let mut out = TextSettings::default();
    visit(&root, &mut |e| {
        if !(e.name.is(CONFIG, "config-item-set")
            && e.attr(CONFIG, "name") == Some(crate::write::TEXT_SETTINGS))
        {
            return;
        }
        for item in e.children_named(CONFIG, "config-item") {
            let text = item.text();
            match item.attr(CONFIG, "name") {
                Some("Hyphenation") => out.hyphenation = Some(text.trim() == "true"),
                Some("Ligatures") => out.ligatures = Some(text.trim() == "true"),
                Some("LargerSpacing") => out.larger_spacing = Some(text.trim() == "true"),
                Some("NoteKind") => out.note_kind = Some(text.trim().to_owned()),
                Some("NoteFormat") => out.note_format = Some(text.trim().to_owned()),
                Some("NoteNumbering") => out.note_numbering = Some(text.trim().to_owned()),
                Some("NoteGap") => out.note_gap = Some(text.trim().to_owned()),
                Some("HeaderMargin") => out.header_margin = Some(text.trim().to_owned()),
                Some("FooterMargin") => out.footer_margin = Some(text.trim().to_owned()),
                Some("LinksInactive") => out.links_inactive = Some(text.trim() == "true"),
                Some("CurrentDatabaseDataSource") => out.merge_source = Some(text.to_owned()),
                Some("CurrentDatabaseCommand") => out.merge_table = Some(text.to_owned()),
                Some("MergeSourceKind") => out.merge_kind = Some(text.trim().to_owned()),
                Some("MergePopulateWith") => {
                    out.merge_populate = text
                        .lines()
                        .filter_map(|line| line.split_once('\t'))
                        .map(|(field, source)| (field.trim(), source.trim()))
                        .filter(|(field, source)| !field.is_empty() && !source.is_empty())
                        .take(1_000)
                        .map(|(field, source)| (field.to_owned(), source.to_owned()))
                        .collect();
                }
                Some("MergeClosestMatch") => {
                    let text = text.trim();
                    out.merge_closest = Some(text.eq_ignore_ascii_case("true") || text == "1");
                }
                Some("BookmarkSuggestions") => {
                    out.bookmark_suggestions = Some(
                        text.lines()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .take(1_000)
                            .map(str::to_owned)
                            .collect(),
                    );
                }
                Some("TrackingPaused") => out.tracking_paused = text.trim() == "true",
                Some("PageLayoutPages") => {
                    out.layout_pages = text
                        .trim()
                        .parse()
                        .ok()
                        .filter(|n| (1..=10_000).contains(n));
                }
                Some("DropCapStyles") => {
                    out.drop_cap_styles = Some(
                        text.lines()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .take(1_000)
                            .map(str::to_owned)
                            .collect(),
                    );
                }
                Some("AuthorColors") => {
                    out.author_colors = text
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .take(1_000)
                        .map(str::to_owned)
                        .collect();
                }
                Some("CustomFormats") => {
                    out.custom_formats = text
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .take(1_000)
                        .map(str::to_owned)
                        .collect();
                }
                Some("ChartStyles") => {
                    out.chart_styles = Some(
                        text.lines()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .take(1_000)
                            .map(str::to_owned)
                            .collect(),
                    );
                }
                Some("Guides") => {
                    out.guides = text
                        .lines()
                        .map(str::trim)
                        .filter(|g| !g.is_empty())
                        .take(1_000)
                        .map(str::to_owned)
                        .collect();
                }
                Some("NeverHyphenate") => {
                    out.never_hyphenate = text
                        .lines()
                        .map(str::trim)
                        .filter(|w| !w.is_empty())
                        .take(100_000)
                        .map(str::to_owned)
                        .collect();
                }
                _ => {}
            }
        }
    });
    out
}

/// Reads the first view of the view settings in the settings stream.
pub(crate) fn view_settings(settings: &str) -> crate::text::ViewSettings {
    let mut out = crate::text::ViewSettings::default();
    let Ok(root) = xml::parse(settings) else {
        return out;
    };
    // The views are the entries of the map named Views, in the set of
    // the view settings.
    fn views(e: &Element) -> Option<&Element> {
        if e.name.is(CONFIG, "config-item-set")
            && e.attr(CONFIG, "name") == Some("ooo:view-settings")
        {
            return e
                .children_named(CONFIG, "config-item-map-indexed")
                .find(|m| m.attr(CONFIG, "name") == Some("Views"))?
                .children_named(CONFIG, "config-item-map-entry")
                .next();
        }
        e.elements().find_map(views)
    }
    let view = views(&root);
    let Some(view) = view else {
        return out;
    };
    for item in view.children_named(CONFIG, "config-item") {
        let text = item.text();
        let text = text.trim();
        match item.attr(CONFIG, "name") {
            Some("ZoomType") => out.zoom_type = text.parse().ok(),
            Some("ZoomFactor") => out.zoom_factor = text.parse().ok(),
            Some("ViewLayoutColumns") => out.columns = text.parse().ok(),
            Some("DeskOutlineView") => out.outline = Some(text == "true"),
            Some("DeskOutlineLevels") => out.outline_levels = text.parse().ok(),
            Some("DeskOutlineFirstLine") => out.outline_first_line = Some(text == "true"),
            Some("DeskOutlineThumbnails") => out.outline_thumbnails = Some(text == "true"),
            Some("DeskMarkupView") => out.markup = Some(text.to_owned()),
            _ => {}
        }
    }
    out
}

/// Reads the shortcuts of styles from the settings stream.
pub(crate) fn style_shortcuts(settings: &str) -> Vec<StyleShortcut> {
    let Ok(root) = xml::parse(settings) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    visit(&root, &mut |e| {
        if !(e.name.is(CONFIG, "config-item-set")
            && e.attr(CONFIG, "name") == Some(crate::write::SHORTCUTS))
        {
            return;
        }
        for item in e.children_named(CONFIG, "config-item") {
            let key = item
                .attr(CONFIG, "name")
                .and_then(|n| n.strip_prefix('F'))
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|k| (1..=8).contains(k));
            let text = item.text();
            let (family, style) = match text.split_once(':') {
                Some(("paragraph", style)) => (Family::Paragraph, style),
                Some(("text", style)) => (Family::Text, style),
                Some(("list", style)) => (Family::List, style),
                _ => continue,
            };
            // One style for each key, the first, however many a file gives.
            if let Some(key) = key
                && !style.is_empty()
                && !found.iter().any(|s: &StyleShortcut| s.key == key)
            {
                found.push(StyleShortcut {
                    key,
                    family,
                    style: style.to_owned(),
                });
            }
        }
    });
    found
}

/// Counts what the reader leaves out of `e`, by the name of its element:
/// tables, whose text it reads as paragraphs, comments, tracked changes
/// and the drawing objects it cannot read, as charts and embedded objects.
///
/// The comments of the paragraphs of the body, of notes, of headers and
/// footers and of text boxes and shapes are read (`body`), those of the
/// paragraphs of tables and of the shapes of groups are not yet.
fn left_out(e: &Element, body: bool, out: &mut Vec<(String, usize)>) {
    for child in e.elements() {
        let name = &child.name;
        if name.is(DRAW, "a") {
            // A link reads its first object only (W102).
            let extra = child
                .elements()
                .filter(|c| crate::draw::draw_object(c, &|_| Vec::new()).is_some())
                .count()
                .saturating_sub(1);
            if extra > 0 {
                match out.iter_mut().find(|(n, _)| n == "object") {
                    Some((_, count)) => *count += extra,
                    None => out.push(("object".to_owned(), extra)),
                }
            }
        }
        let skipped = if name.is(OFFICE, "annotation") {
            if body {
                continue;
            }
            Some("annotation")
        } else if name.is(TEXT, "changed-region") {
            // Read, and those whose marks are not found are counted
            // where the document is read.
            continue;
        } else if name.ns == DRAW && name.local != "a" {
            // Only objects that the reader drops: what is inside the
            // others is theirs.
            if crate::draw::draw_object(child, &|_| Vec::new()).is_none() {
                Some("object")
            } else {
                continue;
            }
        } else {
            None
        };
        if let Some(skipped) = skipped {
            match out.iter_mut().find(|(n, _)| n == skipped) {
                Some((_, count)) => *count += 1,
                None => out.push((skipped.to_owned(), 1)),
            }
        }
        // The text of tables is read, and so is what is in it.
        if !matches!(skipped, Some("annotation" | "changed-region" | "object")) {
            let body = body && !(name.is(TABLE, "table") || name.is(DRAW, "g"));
            left_out(child, body, out);
        }
    }
}

fn visit(e: &Element, f: &mut impl FnMut(&Element)) {
    f(e);
    for child in e.elements() {
        visit(child, f);
    }
}

/// Reads the master pages. The one of the document is that which the first
/// paragraph of the body starts, else "Standard", else the first one.
fn read_masters(styles: &Element, document: &mut TextDocument) {
    let masters: Vec<&Element> = styles
        .child(OFFICE, "master-styles")
        .into_iter()
        .flat_map(|e| e.children_named(STYLE, "master-page"))
        .collect();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (place, master) in masters.iter().enumerate() {
        if let Some(name) = master.attr(STYLE, "name") {
            places.entry(name).or_insert(place);
        }
    }
    let of_body = document.body.first().and_then(|paragraph| {
        let (family, style) = paragraph.starting_style()?;
        master_page_of(style, |name| document.style(family, name))
    });
    let first = of_body
        .and_then(|name| places.get(name))
        .or_else(|| places.get(STANDARD))
        .copied()
        .unwrap_or_default();
    let Some(master) = masters.get(first) else {
        return;
    };
    let first_name = master.attr(STYLE, "name");
    // The master page of the pages after the first one, when another.
    let next = |master: &Element| {
        let name = master.attr(STYLE, "next-style-name")?;
        let next = places.get(name).copied();
        next.filter(|_| master.attr(STYLE, "name") != Some(name))
    };
    let of_pages = next(master).and_then(|place| masters.get(place));
    let layouts = Layouts::of(styles);
    let layout = page_layout(&layouts, of_pages.unwrap_or(master));
    let read: Vec<MasterPage> = masters.iter().map(|m| read_master(&layouts, m)).collect();
    // What the pages that others follow copy of those has a limit (S-031).
    let mut left = MAX_MASTER_BYTES;
    let mut join = |master: &Element, page: &MasterPage| {
        let after = read.get(next(master)?)?;
        left = left.checked_sub(after.weight.0)?;
        Some(page.followed_by(after))
    };
    let joined: Vec<Option<MasterPage>> = (masters.iter().zip(&read))
        .map(|(master, page)| join(master, page))
        .collect();
    let pages = read.into_iter().zip(joined);
    for (place, (master, (page, joined))) in masters.iter().zip(pages).enumerate() {
        let page = joined.unwrap_or(page);
        let name = master.attr(STYLE, "name");
        if place == first {
            document.master = page;
        } else if let Some(name) = name.filter(|_| name != first_name) {
            document.masters.push((name.to_owned(), page));
        }
    }
    document.page_layout = layout.unwrap_or_default();
    document.master_name = first_name.filter(|n| *n != STANDARD).map(str::to_owned);
}

/// What the master pages of a file name, each found in one look (S-049).
struct Layouts<'a> {
    pages: HashMap<&'a str, &'a Element>,
    drawing_pages: HashMap<&'a str, &'a Element>,
}

impl<'a> Layouts<'a> {
    /// Those of a styles.xml: of two with one name, the first.
    fn of(styles: &'a Element) -> Self {
        let automatic = || styles.child(OFFICE, "automatic-styles").into_iter();
        let mut pages = HashMap::new();
        for layout in automatic().flat_map(|e| e.children_named(STYLE, "page-layout")) {
            if let Some(name) = layout.attr(STYLE, "name") {
                pages.entry(name).or_insert(layout);
            }
        }
        let mut drawing_pages = HashMap::new();
        for style in automatic()
            .chain(styles.child(OFFICE, "styles"))
            .flat_map(|e| e.children_named(STYLE, "style"))
            .filter(|style| style.attr(STYLE, "family") == Some("drawing-page"))
        {
            if let Some(name) = style.attr(STYLE, "name") {
                drawing_pages.entry(name).or_insert(style);
            }
        }
        Self {
            pages,
            drawing_pages,
        }
    }

    /// The page layout of a master page.
    fn layout(&self, master: &Element) -> Option<&'a Element> {
        let name = master.attr(STYLE, "page-layout-name")?;
        self.pages.get(name).copied()
    }

    /// The properties of the page layout of a master page.
    fn properties(&self, master: &Element) -> Option<&'a Element> {
        self.layout(master)?.child(STYLE, "page-layout-properties")
    }
}

/// What fills the pages of a master page (W098): the `draw:fill` of its
/// drawing page style, as ODF 1.3 gives it, or of its page layout, as
/// older programs did, or the `fo:background-color` of its page layout.
fn master_background(layouts: &Layouts<'_>, master: &Element) -> Option<PageFill> {
    let page = master
        .attr(DRAW, "style-name")
        .and_then(|name| layouts.drawing_pages.get(name))
        .and_then(|style| style.child(STYLE, "drawing-page-properties"));
    let layout = layouts.properties(master);
    let p = page.filter(|p| p.attr(DRAW, "fill").is_some()).or(layout)?;
    page_fill(p)
}

/// What the properties of a drawing page or a page layout fill it with.
fn page_fill(p: &Element) -> Option<PageFill> {
    let text = |ns, name| p.attr(ns, name).map(str::to_owned);
    let color = p
        .attr(DRAW, "fill-color")
        .and_then(Color::parse)
        .or_else(|| p.attr(FO, "background-color").and_then(Color::parse));
    let fill = match p.attr(DRAW, "fill") {
        Some("none") => return None,
        Some(fill) => fill.to_owned(),
        // Older programs give only the color.
        None if color.is_some() => "solid".to_owned(),
        None => return None,
    };
    Some(PageFill {
        fill,
        color,
        gradient_name: text(DRAW, "fill-gradient-name"),
        image_name: text(DRAW, "fill-image-name"),
        repeat: text(STYLE, "repeat"),
        image_mode: text(DESK, "fill-image-mode"),
        image_width: p.attr(DRAW, "fill-image-width").and_then(Length::parse),
        image_height: p.attr(DRAW, "fill-image-height").and_then(Length::parse),
        tint: p.attr(DESK, "fill-tint").and_then(Color::parse),
        tint_opacity: p
            .attr(DESK, "fill-tint-opacity")
            .and_then(crate::units::parse_percent),
    })
}

/// What a header or a footer has, with the paragraphs of its lists in the
/// place of each.
fn header_children<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    for child in e.elements() {
        if ["list", "list-item", "list-header"]
            .iter()
            .any(|name| child.name.is(TEXT, name))
        {
            header_children(child, out);
        } else {
            out.push(child);
        }
    }
}

/// The headers and footers of a master page, and its background.
fn read_master(layouts: &Layouts<'_>, master: &Element) -> MasterPage {
    let before = crate::budget::table_left();
    let part = |name: &str| {
        master.child(STYLE, name).map(|e| {
            let mut paragraphs = Vec::new();
            collect_paragraphs(e, None, None, &mut paragraphs, &mut Vec::new());
            // The paragraphs of the centre and right fields, last (W096).
            let mut children = Vec::new();
            header_children(e, &mut children);
            let fields: Vec<&str> = children
                .into_iter()
                .rev()
                .map_while(|c| c.attr(DESK, "header-field"))
                .collect();
            let mut centre = Vec::new();
            let mut right = Vec::new();
            if fields.len() <= paragraphs.len() {
                let tail = paragraphs.split_off(paragraphs.len() - fields.len());
                for (paragraph, field) in tail.into_iter().zip(fields.into_iter().rev()) {
                    match field {
                        "center" => centre.push(paragraph),
                        "right" => right.push(paragraph),
                        _ => paragraphs.push(paragraph),
                    }
                }
            }
            HeaderFooter {
                display: e.attr(STYLE, "display") != Some("false"),
                paragraphs,
                centre,
                right,
            }
        })
    };
    let mut read = MasterPage {
        header: part("header"),
        header_first: part("header-first"),
        header_left: part("header-left"),
        footer: part("footer"),
        footer_first: part("footer-first"),
        footer_left: part("footer-left"),
        background: master_background(layouts, master),
        match_previous: master.attr(DESK, "match-previous") == Some("true"),
        num_format: (layouts.properties(master))
            .and_then(|p| p.attr(STYLE, "num-format"))
            .map(str::to_owned),
        objects: master
            .elements()
            .filter_map(|e| crate::draw::draw_object(e, &flow))
            .collect(),
        weight: Weight::default(),
    };
    let tables = crate::budget::spent(before, crate::budget::table_left());
    let cells = tables.cells.saturating_mul(crate::budget::CELL_BYTES);
    let bytes = crate::budget::weight(master).saturating_add(tables.bytes);
    read.weight = Weight(bytes.saturating_add(cells));
    read
}

/// The size of the header or footer of a page layout.
fn header_footer_style(layout: &Element, name: &str, spacing: &str) -> Option<HeaderFooterStyle> {
    let p = layout
        .child(STYLE, name)?
        .child(STYLE, "header-footer-properties")?;
    Some(HeaderFooterStyle {
        min_height: length(p, FO, "min-height").or_else(|| length(p, SVG, "height")),
        spacing: length(p, FO, spacing),
    })
}

/// The page layout of a master page.
fn page_layout(layouts: &Layouts<'_>, master: &Element) -> Option<PageLayout> {
    let layout = layouts.layout(master)?;
    let p = layout.child(STYLE, "page-layout-properties")?;
    Some(PageLayout {
        width: length(p, FO, "page-width"),
        height: length(p, FO, "page-height"),
        margin_top: length(p, FO, "margin-top"),
        margin_bottom: length(p, FO, "margin-bottom"),
        margin_left: length(p, FO, "margin-left"),
        margin_right: length(p, FO, "margin-right"),
        mirrored: layout.attr(STYLE, "page-usage").map(|u| u == "mirrored"),
        columns: p.child(STYLE, "columns").and_then(columns),
        header: header_footer_style(layout, "header-style", "margin-bottom"),
        footer: header_footer_style(layout, "footer-style", "margin-top"),
        writing_mode: p.attr(STYLE, "writing-mode").map(str::to_owned),
    })
}

/// The columns of a section or of the pages, when there are more than
/// one.
pub(crate) fn columns(e: &Element) -> Option<Columns> {
    let count = e
        .attr(FO, "column-count")
        .and_then(|c| c.trim().parse::<u32>().ok())
        .unwrap_or(1)
        .min(u32::from(u8::MAX)) as u8;
    let columns: Vec<Column> = e
        .children_named(STYLE, "column")
        .filter_map(|c| {
            Some(Column {
                rel_width: c
                    .attr(STYLE, "rel-width")?
                    .trim()
                    .trim_end_matches('*')
                    .parse()
                    .ok()?,
                start_indent: length(c, FO, "start-indent").unwrap_or_default(),
                end_indent: length(c, FO, "end-indent").unwrap_or_default(),
            })
        })
        .collect();
    (count > 1).then(|| Columns {
        count,
        gap: length(e, FO, "column-gap"),
        columns,
    })
}

/// A section style.
fn section_style(e: &Element) -> Option<SectionStyle> {
    if !e.name.is(STYLE, "style") || e.attr(STYLE, "family") != Some("section") {
        return None;
    }
    let mut style = SectionStyle {
        name: e.attr(STYLE, "name")?.to_owned(),
        ..SectionStyle::default()
    };
    if let Some(p) = e.child(STYLE, "section-properties") {
        let flag = |name: &str| p.attr(DESK, name).map(|v| v == "true");
        style.margin_left = length(p, FO, "margin-left");
        style.margin_right = length(p, FO, "margin-right");
        style.columns = p.child(STYLE, "columns").and_then(columns);
        style.writing_mode = p.attr(STYLE, "writing-mode").and_then(WritingMode::parse);
        style.space_before = length(p, DESK, "space-before");
        style.space_after = length(p, DESK, "space-after");
        style.new_page = flag("new-page");
        style.dont_balance = p
            .attr(TEXT, "dont-balance-text-columns")
            .map(|v| v == "true");
        style.section_start = p.attr(DESK, "section-start").and_then(|v| match v {
            "any" => Some(SectionStart::Any),
            "left" => Some(SectionStart::Left),
            "right" => Some(SectionStart::Right),
            _ => None,
        });
        style.first_page_different = flag("first-page-different");
        style.left_right_different = flag("left-right-different");
        style.page_number_format = p.attr(DESK, "page-number-format").map(str::to_owned);
        style.hide_first_page = flag("hide-first-page");
    }
    Some(style)
}

fn read_meta(meta: &Element) -> Meta {
    let text = |ns: &str, name: &str| meta.child(ns, name).map(Element::text);
    Meta {
        title: text(DC, "title"),
        subject: text(DC, "subject"),
        description: text(DC, "description"),
        keywords: meta
            .children_named(META, "keyword")
            .map(Element::text)
            .collect(),
        initial_creator: text(META, "initial-creator"),
        creator: text(DC, "creator"),
        generator: text(META, "generator"),
    }
}

/// Where the paragraphs being collected are in a list.
#[derive(Clone)]
struct InList {
    /// The list style, from the nearest list that names one.
    style: Option<String>,
    /// The level, from 0.
    level: u8,
    /// `text:start-value` of the item.
    start: Option<u32>,
    /// `text:style-override` of the item.
    style_override: Option<String>,
    /// `text:continue-numbering` of the outermost list.
    continues: bool,
    /// Whether no paragraph of the outermost list was met yet; shared by
    /// the nested lists.
    first: std::rc::Rc<std::cell::Cell<bool>>,
    /// Whether this is a list header, whose paragraphs have no label.
    header: bool,
}

/// Collects the paragraphs inside an element, looking into lists,
/// sections and tables for theirs. `section` is the style of the section
/// the element is in, or an empty name outside any.
fn collect_paragraphs(
    element: &Element,
    list: Option<&InList>,
    section: Option<&str>,
    out: &mut Vec<Paragraph>,
    objects: &mut Vec<crate::draw::DrawObject>,
) {
    // After a section inside this element, the next paragraph goes back
    // to the section of the element.
    let mut resume = false;
    for child in element.elements() {
        let name = &child.name;
        if name.is(TEXT, "section") {
            let style = child.attr(TEXT, "style-name").unwrap_or_default();
            let first = out.len();
            collect_paragraphs(child, list, Some(style), out, objects);
            // The innermost section that starts at a paragraph names it.
            if let Some(p) = out.get_mut(first)
                && p.section.is_none()
            {
                p.section = Some(style.to_owned());
            }
            resume |= out.len() > first;
            continue;
        }
        let first = out.len();
        if name.is(TEXT, "p") || name.is(TEXT, "h") {
            let mut paragraph = paragraph(child);
            if let Some(list) = list
                && let Some(style) = &list.style
            {
                // A header takes no number.
                paragraph.list = Some(ListMember {
                    style: style.clone(),
                    level: list.level,
                    start: list.start.filter(|_| !list.header),
                    style_override: list.style_override.clone(),
                    first: list.first.replace(false),
                    continues: list.continues,
                    header: list.header,
                });
            }
            out.push(paragraph);
        } else if name.is(TEXT, "list") {
            collect_list(child, list, section, out, objects);
        } else if name.is(TEXT, "table-of-content") {
            // The entries, after the title of the table if it has one.
            let scope = child.attr(DESK, "toc-scope").map(str::to_owned);
            if let Some(body) = child.child(TEXT, "index-body") {
                for part in body.elements() {
                    if part.name.is(TEXT, "p") || part.name.is(TEXT, "h") {
                        let mut paragraph = paragraph(part);
                        paragraph.toc = true;
                        paragraph.toc_scope.clone_from(&scope);
                        out.push(paragraph);
                    } else {
                        collect_paragraphs(part, list, section, out, objects);
                    }
                }
            }
        } else if name.is(TABLE, "table") {
            // A table in the text, in a line of its own.
            let mut object = crate::draw::DrawObject::new(crate::draw::DrawKind::Table(
                crate::table::read_table(child, &flow),
            ));
            object.anchor = Some("as-char".into());
            out.push(Paragraph {
                spans: vec![Span {
                    field: Some(Field::Object(Box::new(object))),
                    ..Span::default()
                }],
                ..Paragraph::default()
            });
        } else if name.ns == DRAW {
            // Objects outside paragraphs, as those anchored to pages.
            objects.extend(crate::draw::draw_object(child, &flow));
        } else if name.is(OFFICE, "annotation")
            || name.is(TEXT, "tracked-changes")
            || name.is(OFFICE, "change-info")
            || name.is(DESK, "page-templates")
        {
            // Comments, tracked changes and what is said of a change, as
            // its comment, are not part of the text flow.
        } else {
            collect_paragraphs(child, list, section, out, objects);
        }
        if resume && let Some(p) = out.get_mut(first) {
            if p.section.is_none() {
                p.section = Some(section.unwrap_or_default().to_owned());
            }
            resume = false;
        }
    }
}

/// Collects the paragraphs of the items of a `text:list`, which `list` is
/// the outer one of.
fn collect_list(
    element: &Element,
    list: Option<&InList>,
    section: Option<&str>,
    out: &mut Vec<Paragraph>,
    objects: &mut Vec<crate::draw::DrawObject>,
) {
    let style = element.attr(TEXT, "style-name").map(str::to_owned);
    let inner = match list {
        Some(outer) => InList {
            style: style.or_else(|| outer.style.clone()),
            level: (outer.level + 1).min(9),
            start: None,
            style_override: None,
            ..outer.clone()
        },
        None => InList {
            style,
            level: 0,
            start: None,
            style_override: None,
            continues: element.attr(TEXT, "continue-numbering") == Some("true")
                || element.attr(TEXT, "continue-list").is_some(),
            first: std::rc::Rc::new(std::cell::Cell::new(true)),
            header: false,
        },
    };
    for item in element.elements() {
        let item_list = InList {
            start: item
                .attr(TEXT, "start-value")
                .and_then(|v| v.trim().parse().ok()),
            style_override: item.attr(TEXT, "style-override").map(str::to_owned),
            header: item.name.is(TEXT, "list-header"),
            ..inner.clone()
        };
        collect_paragraphs(item, Some(&item_list), section, out, objects);
    }
}

/// The paragraphs of a text box, a shape or a cell, with those of its
/// lists.
pub(crate) fn flow(element: &Element) -> Vec<Paragraph> {
    let mut out = Vec::new();
    for child in element.elements() {
        if child.name.is(TEXT, "p") || child.name.is(TEXT, "h") {
            out.push(paragraph(child));
        } else if child.name.is(TEXT, "list") {
            collect_list(child, None, None, &mut out, &mut Vec::new());
        }
    }
    out
}

/// Builds the spans of a paragraph, collapsing white space as ODF says:
/// runs of spaces, tabs and newlines in the XML are one space, and none at
/// the start of the paragraph.
struct SpanBuilder {
    spans: Vec<Span>,
    collapse: bool,
    /// The link and the bookmark that the text read now is in.
    link: Option<String>,
    bookmark: Option<String>,
    /// The reading of the `text:ruby` read now (W071).
    ruby: Option<String>,
    /// The bookmarks of one point met.
    marks: Vec<String>,
    /// The drawing objects met.
    frames: Vec<crate::draw::DrawObject>,
}

impl SpanBuilder {
    fn push(&mut self, style: Option<&str>, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.spans.last_mut() {
            Some(last)
                if last.style.as_deref() == style
                    && last.field.is_none()
                    && last.link == self.link
                    && last.bookmark == self.bookmark
                    && last.ruby == self.ruby =>
            {
                last.text.push_str(text);
            }
            _ => self.spans.push(Span {
                style: style.map(str::to_owned),
                text: text.to_owned(),
                field: None,
                link: self.link.clone(),
                bookmark: self.bookmark.clone(),
                ruby: self.ruby.clone(),
            }),
        }
    }

    /// Adds a field with the text it shows.
    fn field(&mut self, style: Option<&str>, e: &Element, field: Field) {
        self.spans.push(Span {
            style: style.map(str::to_owned),
            text: e.text(),
            field: Some(field),
            link: self.link.clone(),
            bookmark: self.bookmark.clone(),
            ruby: self.ruby.clone(),
        });
        self.collapse = false;
    }

    /// Adds a note, with its citation as the text it shows.
    fn note(&mut self, style: Option<&str>, e: &Element) {
        let citation = e.child(TEXT, "note-citation");
        let mut body = Vec::new();
        // Its paragraphs, with the lists they are items of (B-075); the
        // objects of its paragraphs are in their spans.
        if let Some(b) = e.child(TEXT, "note-body") {
            collect_paragraphs(b, None, None, &mut body, &mut Vec::new());
        }
        let note = Note {
            id: e.attr(TEXT, "id").map(str::to_owned),
            endnote: e.attr(TEXT, "note-class") == Some("endnote"),
            label: citation
                .and_then(|c| c.attr(TEXT, "label"))
                .map(str::to_owned),
            body,
        };
        self.spans.push(Span {
            style: style.map(str::to_owned),
            text: citation.map(Element::text).unwrap_or_default(),
            field: Some(Field::Note(Box::new(note))),
            link: self.link.clone(),
            bookmark: self.bookmark.clone(),
            ruby: self.ruby.clone(),
        });
        self.collapse = false;
    }

    /// Adds a comment where the text it is on starts (W149). It leaves the
    /// white space around it as if it were not there.
    fn annotation(&mut self, e: &Element) {
        let annotation = read_annotation(e);
        self.spans.push(Span {
            field: Some(Field::Annotation(Box::new(annotation))),
            link: self.link.clone(),
            bookmark: self.bookmark.clone(),
            ruby: self.ruby.clone(),
            ..Span::default()
        });
    }

    fn xml_text(&mut self, style: Option<&str>, text: &str) {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r') {
                if !self.collapse {
                    out.push(' ');
                    self.collapse = true;
                }
            } else {
                out.push(c);
                self.collapse = false;
            }
        }
        self.push(style, &out);
    }

    fn literal(&mut self, style: Option<&str>, text: &str) {
        self.push(style, text);
        self.collapse = false;
    }

    fn content(&mut self, element: &Element, style: Option<&str>) {
        for node in &element.children {
            match node {
                Node::Text(text) => self.xml_text(style, text),
                Node::Element(child) => self.inline(child, style),
            }
        }
    }

    fn inline(&mut self, e: &Element, style: Option<&str>) {
        let name = &e.name;
        if name.ns == TEXT {
            match name.local.as_str() {
                "span" => return self.content(e, e.attr(TEXT, "style-name").or(style)),
                "s" => {
                    let count = e
                        .attr(TEXT, "c")
                        .and_then(|c| c.parse().ok())
                        .unwrap_or(1usize)
                        .clamp(1, MAX_SPACES);
                    return self.literal(style, &" ".repeat(count));
                }
                "tab" => return self.literal(style, "\t"),
                "line-break" => return self.literal(style, &LINE_BREAK.to_string()),
                // The page number of another page is only its text.
                "page-number" if e.attr(TEXT, "select-page").is_none_or(|p| p == "current") => {
                    let num_format = e.attr(STYLE, "num-format").map(str::to_owned);
                    return self.field(style, e, Field::PageNumber { num_format });
                }
                "page-count" => {
                    let num_format = e.attr(STYLE, "num-format").map(str::to_owned);
                    return self.field(style, e, Field::PageCount { num_format });
                }
                "date" => {
                    let pattern = e.attr(DESK, "pattern").map(str::to_owned);
                    let fixed = e.attr(TEXT, "fixed") == Some("true");
                    return self.field(style, e, Field::Date { pattern, fixed });
                }
                "file-name" => {
                    let display = e.attr(TEXT, "display").unwrap_or("full").to_owned();
                    return self.field(style, e, Field::FileName { display });
                }
                "database-display" => {
                    let get = |ns, name| e.attr(ns, name).unwrap_or_default().to_owned();
                    let field = Field::Database {
                        database: get(TEXT, "database-name"),
                        table: get(TEXT, "table-name"),
                        column: get(TEXT, "column-name"),
                        sender: e.attr(DESK, "merge-sender") == Some("true"),
                        single_line: e.attr(DESK, "single-line") == Some("true"),
                        // Without the mark of Desk, the text of a field
                        // that has no datum is its column, which
                        // LibreOffice writes in angle brackets.
                        filled: e.attr(DESK, "filled").map_or_else(
                            || {
                                let text = e.text();
                                let column = e.attr(TEXT, "column-name").unwrap_or_default();
                                !text.is_empty() && text != column && text != format!("<{column}>")
                            },
                            |f| f == "true",
                        ),
                        datum: e.attr(DESK, "datum").map(str::to_owned),
                    };
                    return self.field(style, e, field);
                }
                "note" => return self.note(style, e),
                "ruby" => {
                    // The text of its base, with its reading (W071).
                    let reading = e
                        .child(TEXT, "ruby-text")
                        .map(Element::text)
                        .filter(|t| !t.is_empty());
                    if let Some(base) = e.child(TEXT, "ruby-base") {
                        let outer = std::mem::replace(&mut self.ruby, reading);
                        self.content(base, style);
                        self.ruby = outer;
                    }
                    return;
                }
                "a" => {
                    let outer = self.link.take();
                    self.link = e.attr(XLINK, "href").map(str::to_owned);
                    // LibreOffice gives the look of a link here.
                    self.content(e, e.attr(TEXT, "style-name").or(style));
                    self.link = outer;
                    return;
                }
                "bookmark" => {
                    if let Some(name) = e.attr(TEXT, "name") {
                        self.marks.push(name.to_owned());
                    }
                    return;
                }
                "bookmark-start" => {
                    self.bookmark = e.attr(TEXT, "name").map(str::to_owned);
                    return;
                }
                "bookmark-end" => {
                    if self.bookmark.as_deref() == e.attr(TEXT, "name") {
                        self.bookmark = None;
                    }
                    return;
                }
                "bookmark-ref" if e.attr(TEXT, "reference-format") == Some("page") => {
                    let name = e.attr(TEXT, "ref-name").unwrap_or_default().to_owned();
                    return self.field(style, e, Field::PageOf { name });
                }
                "change" | "change-start" | "change-end" => {
                    let id = e.attr(TEXT, "change-id").unwrap_or_default().to_owned();
                    let field = match name.local.as_str() {
                        "change" => Field::Change { id },
                        "change-start" => Field::ChangeStart { id },
                        _ => Field::ChangeEnd { id },
                    };
                    self.spans.push(Span {
                        field: Some(field),
                        link: self.link.clone(),
                        bookmark: self.bookmark.clone(),
                        ruby: self.ruby.clone(),
                        ..Span::default()
                    });
                    return;
                }
                // Reference marks and the like add no text of their own.
                "reference-mark"
                | "reference-mark-start"
                | "reference-mark-end"
                | "soft-page-break"
                | "tracked-changes" => return,
                _ => {}
            }
        }
        if name.ns == DRAW {
            match crate::draw::draw_object(e, &flow) {
                Some(object) if object.anchor.as_deref() == Some("as-char") => {
                    // In the line of the text, where it is.
                    self.spans.push(Span {
                        style: style.map(str::to_owned),
                        text: String::new(),
                        field: Some(Field::Object(Box::new(object))),
                        link: self.link.clone(),
                        bookmark: self.bookmark.clone(),
                        ruby: self.ruby.clone(),
                    });
                    self.collapse = false;
                }
                Some(object) => self.frames.push(object),
                None => {}
            }
            return;
        }
        if name.is(OFFICE, "annotation") {
            return self.annotation(e);
        }
        if name.is(OFFICE, "annotation-end") {
            self.spans.push(Span {
                field: Some(Field::AnnotationEnd {
                    name: e.attr(OFFICE, "name").unwrap_or_default().to_owned(),
                }),
                link: self.link.clone(),
                bookmark: self.bookmark.clone(),
                ruby: self.ruby.clone(),
                ..Span::default()
            });
            return;
        }
        // Links, fields and anything else: their text.
        self.content(e, style);
    }
}

/// A tracked change: a `text:changed-region` with its insertion,
/// deletion or change of formatting.
fn changed_region(e: &Element) -> Option<ChangedRegion> {
    let id = e.attr(TEXT, "id").or_else(|| e.attr(XML, "id"))?.to_owned();
    let (kind, change) = [
        ("insertion", ChangeKind::Insertion),
        ("deletion", ChangeKind::Deletion),
        ("format-change", ChangeKind::FormatChange),
    ]
    .into_iter()
    .find_map(|(name, kind)| Some((kind, e.child(TEXT, name)?)))?;
    let info = change.child(OFFICE, "change-info");
    let element = |ns: &str, local: &str| info.and_then(|i| i.child(ns, local)).map(Element::text);
    let mut deleted = Vec::new();
    if kind == ChangeKind::Deletion {
        let mut objects = Vec::new();
        collect_paragraphs(change, None, None, &mut deleted, &mut objects);
    }
    Some(ChangedRegion {
        id,
        kind,
        creator: element(DC, "creator"),
        date: element(DC, "date"),
        deleted,
        previous_style: (kind == ChangeKind::FormatChange)
            .then(|| change.attr(DESK, "style-name").map(str::to_owned))
            .flatten(),
        previous_paragraph_style: (kind == ChangeKind::FormatChange)
            .then(|| change.attr(DESK, "paragraph-style-name").map(str::to_owned))
            .flatten(),
        change_name: change.attr(DESK, "change-name").map(str::to_owned),
    })
}

/// A comment: an `office:annotation`, or the `desk:annotation` of a
/// drawing object (odf-extensions.md), whose name is `desk:name`.
pub(crate) fn read_annotation(e: &Element) -> Annotation {
    let lines: Vec<String> = e
        .elements()
        .filter(|c| c.name.is(TEXT, "p") || c.name.is(TEXT, "h"))
        .map(|c| paragraph(c).text())
        .collect();
    let element = |ns: &str, local: &str| e.child(ns, local).map(Element::text);
    Annotation {
        name: e
            .attr(OFFICE, "name")
            .or_else(|| e.attr(DESK, "name"))
            .map(str::to_owned),
        parent: e
            .attr(DESK, "parent-name")
            .or_else(|| e.attr(LOEXT, "parent-name"))
            .map(str::to_owned),
        creator: element(DC, "creator"),
        date: element(DC, "date"),
        text: lines.join("\n"),
    }
}

/// The comments on a slide or a sheet itself: the children of `e` that
/// `is_comment` accepts.
pub(crate) fn placed_annotations(
    e: &Element,
    is_comment: impl Fn(&Element) -> bool,
) -> Vec<crate::PlacedAnnotation> {
    e.elements()
        .filter(|c| is_comment(c))
        .map(|c| {
            let pair = |a: &str, b: &str| length(c, SVG, a).zip(length(c, SVG, b));
            crate::PlacedAnnotation {
                annotation: read_annotation(c),
                at: pair("x", "y"),
                size: pair("width", "height"),
            }
        })
        .collect()
}

pub(crate) fn paragraph(e: &Element) -> Paragraph {
    let mut builder = SpanBuilder {
        spans: Vec::new(),
        collapse: true,
        link: None,
        bookmark: None,
        ruby: None,
        marks: Vec::new(),
        frames: Vec::new(),
    };
    builder.content(e, None);
    Paragraph {
        style: e.attr(TEXT, "style-name").map(str::to_owned),
        outline_level: e.name.is(TEXT, "h").then(|| {
            e.attr(TEXT, "outline-level")
                .and_then(|l| l.parse().ok())
                .unwrap_or(1)
        }),
        list: None,
        section: None,
        marks: builder.marks,
        toc: false,
        toc_scope: None,
        spans: builder.spans,
        frames: builder.frames,
    }
}

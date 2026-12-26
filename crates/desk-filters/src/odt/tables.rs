// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tables and charts in ODF (TAB-01, GRF-01, IOP-01).
//!
//! A table is written as a `table:table` that other programs read, with
//! its cells, values, formulas, merges, widths and look, and with all that
//! Desk keeps of it in `desk:table`, which Desk reads back first. A chart
//! is an object of its own in the package, an `office:chart` with its
//! data, and Desk keeps all of it in `desk:chart`.

use desk_chart::{BarShape, Chart, ChartData, ChartKind, RadarStyle, Scale};
use desk_model::{
    Alignment, CharAttrs, CharFormat, Document, ImageFill, NodeId, Paragraph, Picture, RichText,
};
use desk_odf as odf;
use desk_table::{
    Area, Border, CellFill, Content, Format, HAlign, Line, LineStyle, Lines, Locale, Num, PartText,
    PartTexts, Rgba, TableStyle, VAlign,
};

use super::data_styles::{self, currency_code, currency_symbol};
use super::{Source, odf_color, rgba};

/// A table of the model.
pub(crate) type Table = desk_model::Table;

/// The language of the text of an ODF document, from its default style,
/// which the numbers of its merged cells are written in; without one, the
/// locale of the system, as [`Document::locale`] takes.
fn odf_locale(source: &odf::TextDocument) -> Locale {
    // A document of Desk has it in the default paragraph style.
    let standard = source.style(odf::Family::Paragraph, super::DEFAULT_STYLE);
    let standard = standard.map(|style| &style.properties.text);
    let text = standard
        .filter(|text| text.language.is_some())
        .unwrap_or(&source.default_style.text);
    match text.language.as_deref() {
        Some(language) if !language.is_empty() && !matches!(language, "zxx" | "und") => {
            // With the script, as Serbian in Latin letters (B-043).
            let mut tag = language.to_owned();
            for part in [text.script.as_deref(), text.country.as_deref()]
                .into_iter()
                .flatten()
            {
                tag.push('-');
                tag.push_str(part);
            }
            Locale::from_tag(&tag)
        }
        _ => Locale::system(),
    }
}

fn pt(thousandths: u32) -> odf::Length {
    odf::Length(f64::from(thousandths) / 1000.0)
}

fn thousandths(length: odf::Length) -> u32 {
    (length.0 * 1000.0).round().clamp(0.0, f64::from(u32::MAX)) as u32
}

fn odf_border(b: Option<Border>) -> Option<odf::Border> {
    let b = b?;
    Some(odf::Border::Line {
        width: pt(b.width),
        style: match b.style {
            LineStyle::Solid => odf::BorderLine::Solid,
            LineStyle::Dashed => odf::BorderLine::Dashed,
            LineStyle::Dotted => odf::BorderLine::Dotted,
        },
        color: odf_color(b.color),
    })
}

fn model_border(b: Option<odf::Border>) -> Option<Border> {
    match b? {
        odf::Border::None => None,
        odf::Border::Line {
            width,
            style,
            color,
        } => Some(Border {
            width: thousandths(width),
            color: rgba(color),
            style: match style {
                odf::BorderLine::Solid => LineStyle::Solid,
                odf::BorderLine::Dashed => LineStyle::Dashed,
                odf::BorderLine::Dotted => LineStyle::Dotted,
            },
        }),
    }
}

pub(crate) fn text_paragraphs(text: &str) -> Vec<odf::Paragraph> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|line| odf::Paragraph {
            spans: vec![odf::Span {
                text: line.to_owned(),
                ..odf::Span::default()
            }],
            ..odf::Paragraph::default()
        })
        .collect()
}

/// An ISO 8601 date and time of a day count from 30 December 1899.
fn iso_date(days: f64) -> String {
    let total = (days * 86_400_000.0).round() as i64;
    let (y, m, d) = desk_formula::date_from_days(total.div_euclid(86_400_000));
    let rest = total.rem_euclid(86_400_000);
    let (secs, parts) = (rest / 1000, rest % 1000);
    let date = format!("{y:04}-{m:02}-{d:02}");
    if rest == 0 {
        return date;
    }
    let time = format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
    let parts = if parts > 0 {
        format!(".{parts:03}")
    } else {
        String::new()
    };
    format!("{date}T{time}{parts}")
}

fn parse_iso_date(text: &str) -> Option<f64> {
    let (date, time) = text.split_once('T').unwrap_or((text, ""));
    let mut parts = date.split('-').map(|p| p.parse::<i32>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let mut days = desk_formula::days_from_date(y, m, d) as f64;
    let mut t = time.split(':').map(|p| p.parse::<f64>().unwrap_or(0.0));
    if !time.is_empty() {
        let (h, mi, s) = (
            t.next().unwrap_or(0.0),
            t.next().unwrap_or(0.0),
            t.next().unwrap_or(0.0),
        );
        days += (h * 3600.0 + mi * 60.0 + s) / 86_400.0;
    }
    Some(days)
}

/// `PT12H30M00S` of a length of time in days.
fn iso_duration(days: f64) -> String {
    let total = (days.abs() * 86_400_000.0).round() as i64;
    let (secs, parts) = (total / 1000, total % 1000);
    let parts = if parts > 0 {
        format!(".{parts:03}")
    } else {
        String::new()
    };
    format!(
        "{}PT{}H{:02}M{:02}{parts}S",
        if days < 0.0 { "-" } else { "" },
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

fn parse_iso_duration(text: &str) -> Option<f64> {
    let negative = text.starts_with('-');
    let rest = text.trim_start_matches('-').strip_prefix('P')?;
    let mut days = 0.0;
    let mut number = String::new();
    let mut time = false;
    for c in rest.chars() {
        match c {
            'T' => time = true,
            '0'..='9' | '.' | ',' => number.push(if c == ',' { '.' } else { c }),
            _ => {
                let n: f64 = number.parse().ok()?;
                number.clear();
                days += match (c, time) {
                    ('D', _) => n,
                    ('H', true) => n / 24.0,
                    ('M', true) => n / 1440.0,
                    ('S', true) => n / 86_400.0,
                    _ => return None,
                };
            }
        }
    }
    Some(if negative { -days } else { days })
}

/// The automatic styles that the parts of a table take.
pub(crate) trait TableStyles {
    /// The name of an automatic style of a family with these properties.
    fn table_style(&mut self, family: odf::Family, properties: odf::Properties) -> String;

    /// The name of the data style that writes the values of a cell (T084).
    fn data_style(&mut self, written: super::data_styles::Written) -> String;

    /// The name of what a cell with a control can take, in a spreadsheet
    /// (T089).
    fn validation(&mut self, format: &Format) -> Option<String>;

    /// The path in the package of a picture that fills a cell (TAB-22).
    fn cell_picture(&mut self, picture: &Picture) -> String;

    /// Keeps the picture that filled a cell before a tracked change, by the
    /// name of the change.
    fn tracked_picture(&mut self, change: &str, picture: &Picture);

    /// The paragraphs of a cell that have looks of their own (B-317).
    fn cell_text(
        &mut self,
        paragraphs: &[Paragraph],
        track: &mut super::Track,
    ) -> Vec<odf::Paragraph>;

    /// The properties of the letters of a cell.
    fn cell_letters(&mut self, attrs: &CharAttrs, resolved: &CharFormat) -> odf::TextProperties;
}

/// The paragraphs of a cell with the places of the objects in it, each
/// in a paragraph of its own after the text, where the objects are
/// written as characters (W106).
fn with_objects(
    mut paragraphs: Vec<odf::Paragraph>,
    objects: &[std::num::NonZeroU64],
) -> Vec<odf::Paragraph> {
    for &id in objects {
        let mut placeholder = odf::DrawObject::new(odf::DrawKind::Group(Vec::new()));
        placeholder.name = Some(super::objects::inline_placeholder(NodeId::from_nonzero(id)));
        paragraphs.push(odf::Paragraph {
            spans: vec![odf::Span {
                field: Some(odf::Field::Object(Box::new(placeholder))),
                ..odf::Span::default()
            }],
            ..odf::Paragraph::default()
        });
    }
    paragraphs
}

/// Whether a paragraph holds objects and nothing else.
pub(super) fn holds_objects_only(paragraph: &odf::Paragraph) -> bool {
    !paragraph.spans.is_empty()
        && paragraph
            .spans
            .iter()
            .all(|s| matches!(s.field, Some(odf::Field::Object(_))) && s.text.trim().is_empty())
}

/// A table of the model as ODF.
pub(crate) fn export_table(
    table: &Table,
    locale: &Locale,
    styles: &mut dyn TableStyles,
    document: &Document,
) -> odf::Table {
    let values = document.table_values(table, desk_table::now(), locale);
    let mut cells_of = document.formula_cells(table);
    // Where the tables are in the sheets of the file.
    let places =
        (document.is_spreadsheet() && table.has_links()).then(|| super::sheets::places(document));
    let mut track = super::Track::new(document);
    let slides = document.is_presentation();
    let follows = (table.follows)
        .and_then(|id| document.table_styles().get(NodeId::from_nonzero(id)))
        .map(|style| style.name.to_string());
    let mut pictures = std::collections::HashMap::new();
    let (lines, letters) = desk_model::table_look(&table.style, table.options.right_to_left);
    let cell_styles = document.styles().with_cell_look(lines, letters);
    // The comments of the cells are their annotations; the identifiers
    // the cells keep are those of this document only.
    // So are those of the objects in the cells, which are written in the
    // paragraphs of the cells (W106).
    let cell_objects = table.cell_objects();
    let kept = if table.comments().is_empty() && cell_objects.is_empty() {
        None
    } else {
        let mut kept = table.clone();
        for ((r, c), _) in table.comments() {
            kept.cell_mut(r, c).comment = None;
        }
        for ((r, c), _) in &cell_objects {
            kept.cell_mut(*r, *c).objects = Default::default();
        }
        Some(kept)
    };
    let mut out = odf::Table {
        name: Some(if table.name.is_empty() {
            "Tabela".to_owned()
        } else {
            table.name.clone()
        }),
        // LibreOffice reads no header of a table of a slide.
        header_columns: if slides { 0 } else { table.header_cols() } as usize,
        header_rows: if slides { 0 } else { table.header_rows() } as usize,
        template: follows,
        desk: serde_json::to_string(kept.as_ref().unwrap_or(table)).ok(),
        ..odf::Table::default()
    };
    out.style = Some(
        styles.table_style(
            odf::Family::Table,
            odf::Properties {
                table: odf::TableProperties {
                    width: Some(pt(table.total_width())),
                    writing_mode: table
                        .options
                        .right_to_left
                        .then_some(odf::WritingMode::RlTb),
                    ..odf::TableProperties::default()
                },
                ..odf::Properties::default()
            },
        ),
    );
    for c in 0..table.cols() {
        let style = styles.table_style(
            odf::Family::TableColumn,
            odf::Properties {
                table: odf::TableProperties {
                    column_width: Some(pt(table.width(c))),
                    ..odf::TableProperties::default()
                },
                ..odf::Properties::default()
            },
        );
        out.columns.push(odf::TableColumn {
            style: Some(style),
            default_cell_style: None,
        });
    }
    let fixed = table.options.fixed_rows;
    for r in 0..table.rows() {
        let height = Some(pt(table.height(r)));
        let style = styles.table_style(
            odf::Family::TableRow,
            odf::Properties {
                table: odf::TableProperties {
                    row_height: height.filter(|_| fixed),
                    min_row_height: height.filter(|_| !fixed),
                    ..odf::TableProperties::default()
                },
                ..odf::Properties::default()
            },
        );
        let mut row = odf::TableRow {
            style: Some(style),
            cells: Vec::new(),
        };
        for c in 0..table.cols() {
            let span = table.span(r, c);
            if (span.row, span.col) != (r, c) {
                row.cells.push(odf::TableCell {
                    covered: true,
                    ..odf::TableCell::default()
                });
                continue;
            }
            let cell = table.cell(r, c);
            let shown = table.shown(&values, r, c, locale);
            let value = values.get(r, c);
            let own = &cell.style.text;
            // With what the table sets for the part where it is (NEST-01).
            let look =
                &desk_model::look_in(table, table.region(r, c), &cell.style, document.styles());
            let sample = desk_model::sample_at(table, r, c, document.styles());
            let letter = sample.runs().next().and_then(|run| run.style);
            // Other programs take the letters of a cell from the style of the
            // cell, and more than letters from its paragraphs alone.
            let letters_only = look.is_of_letters();
            let mut paragraphs = match &cell.content {
                Content::Text(text) if !text.is_plain() && letters_only => {
                    styles.cell_text(&text.paragraphs(), &mut track)
                }
                _ if letters_only => text_paragraphs(&shown.text),
                content => {
                    let text = match content {
                        Content::Text(text) => text.clone(),
                        _ => shown.text.as_str().into(),
                    };
                    let text =
                        desk_model::spread(&sample, &text.paragraphs(), Some(document.styles()));
                    styles.cell_text(&text, &mut track)
                }
            };
            if let Some(link) = table.link(&values, r, c) {
                for span in paragraphs.iter_mut().flat_map(|p| &mut p.spans) {
                    span.link = Some(link.to_string());
                }
            }
            let look_names = (!own.is_basic()).then(|| {
                let sample = styles.cell_text(std::slice::from_ref(own.paragraph()), &mut track);
                let paragraph = sample.into_iter().next().unwrap_or_default();
                let letter = paragraph.spans.into_iter().next();
                (paragraph.style, letter.and_then(|span| span.style))
            });
            let mut out_cell = odf::TableCell {
                look: look_names,
                columns_spanned: span.cols,
                rows_spanned: span.rows,
                paragraphs: with_objects(paragraphs, &cell.objects),
                annotations: super::comments::cell_annotations(document, cell.comment),
                ..odf::TableCell::default()
            };
            if let Content::Formula(f) = &cell.content
                && let Ok(parsed) = desk_formula::Formula::parse(f.trim_start_matches('='))
            {
                out_cell.matrix = values.array(r, c).map(|(rows, cols)| (cols, rows));
                let parsed = if out_cell.matrix.is_none() {
                    parsed.as_one_value()
                } else {
                    parsed
                };
                let mut read = cells_of.of(&parsed);
                if let Some(places) = &places {
                    read = super::sheets::in_sheets(&read, places);
                }
                out_cell.formula = Some(read.to_odf());
            }
            use desk_formula::Value;
            let written = table.format(&values, r, c);
            let (kind, v) = match value {
                Value::Number(n) => match written {
                    Format::Percent { .. } => ("percentage", n.to_string()),
                    Format::Currency { .. } => ("currency", n.to_string()),
                    _ => ("float", n.to_string()),
                },
                Value::Bool(b) => ("boolean", b.to_string()),
                Value::Date(d) => ("date", iso_date(*d)),
                Value::Duration(d) => ("time", iso_duration(*d)),
                // The text of the cell, where its format adds more to it.
                Value::Text(text) if **text != *shown.text => ("string", text.to_string()),
                Value::Text(_) | Value::Error(_) => ("string", String::new()),
                Value::Empty => ("", String::new()),
            };
            if !kind.is_empty() {
                out_cell.value_type = Some(kind.to_owned());
                if !v.is_empty() {
                    out_cell.value = Some(v);
                }
            }
            // ODF allows `office:currency` only on a cell whose value is
            // money: text in a currency cell, as tab-28 has, goes without.
            if let Format::Currency { symbol, .. } = written
                && kind == "currency"
            {
                out_cell.currency = Some(currency_code(symbol, locale));
            }
            let data_style = data_styles::export(written, value, locale);
            out_cell.validation = styles.validation(&cell.format);
            if let Some(tracked) = &cell.tracked
                && let Some(CellFill::Image { picture, .. }) = &tracked.style.fill
            {
                styles.tracked_picture(&super::changes::cell_change(tracked), picture);
            }
            let style = &cell.style;
            let format = cell_styles.resolve_character(sample.style(), letter, look.letters());
            let mut letters = if letters_only {
                look.letters().clone()
            } else {
                CharAttrs::from(format.clone()).difference(&CharFormat::default())
            };
            letters.font_family = Some(format.font_family.clone());
            letters.font_size = Some(format.font_size);
            let stands = cell_styles.resolve_paragraph(sample.style(), sample.attrs());
            let properties = odf::Properties {
                table: odf::TableProperties {
                    background: table.background(r, c).map(odf_color),
                    background_image: match table.cell_fill(r, c) {
                        Some(CellFill::Image { picture, mode, .. }) => {
                            // Many cells can share one, which is looked for
                            // among those of the file once.
                            let href = pictures.entry(picture.data().as_ptr());
                            let href = href.or_insert_with(|| styles.cell_picture(&picture));
                            Some(odf::BackgroundImage {
                                href: href.clone(),
                                repeat: repeat_of(mode).to_owned(),
                            })
                        }
                        _ => None,
                    },
                    padding: Some(pt(table.inset(r, c))),
                    border_top: odf_border(table.h_border(r, c)),
                    border_bottom: odf_border(table.h_border(span.row_end(), c)),
                    border_left: odf_border(table.v_border(r, c)),
                    border_right: odf_border(table.v_border(r, span.col_end())),
                    vertical_align: Some(
                        match style.v_align {
                            VAlign::Top => "top",
                            VAlign::Middle => "middle",
                            VAlign::Bottom => "bottom",
                        }
                        .to_owned(),
                    ),
                    wrap_option: (!style.wrap).then(|| "no-wrap".to_owned()),
                    data_style: data_style.map(|written| styles.data_style(written)),
                    ..odf::TableProperties::default()
                },
                paragraph: odf::ParagraphProperties {
                    align: match stands.alignment {
                        Alignment::Auto => None,
                        Alignment::Left => Some(odf::TextAlign::Start),
                        Alignment::Center => Some(odf::TextAlign::Center),
                        Alignment::Right => Some(odf::TextAlign::End),
                        Alignment::Justify => Some(odf::TextAlign::Justify),
                    },
                    ..odf::ParagraphProperties::default()
                },
                text: styles.cell_letters(&letters, &format),
                ..odf::Properties::default()
            };
            out_cell.style = Some(styles.table_style(odf::Family::TableCell, properties));
            row.cells.push(out_cell);
        }
        out.rows.push(row);
    }
    out
}

fn style_of<'a>(
    source: &Source<'a>,
    family: odf::Family,
    name: Option<&str>,
) -> Option<&'a odf::Style> {
    source.style(family, name?)
}

/// Whether every row of a table of a text document has the height it is
/// given, and no more: with one that grows, all of them do in Desk.
pub(super) fn keeps_heights(source: &Source<'_>, table: &odf::Table) -> bool {
    let fixed = |row: &odf::TableRow| {
        style_of(source, odf::Family::TableRow, row.style.as_deref())
            .is_some_and(|style| style.properties.table.row_height.is_some())
    };
    !table.rows.is_empty() && table.rows.iter().all(fixed)
}

/// How ODF repeats a picture that fills a cell. It has no word for one in its
/// proportions, which `desk:table` keeps.
fn repeat_of(mode: ImageFill) -> &'static str {
    match mode {
        ImageFill::Tile(_) => "repeat",
        ImageFill::OriginalSize => "no-repeat",
        ImageFill::ScaleToFill | ImageFill::ScaleToFit | ImageFill::Stretch => "stretch",
    }
}

/// The picture that fills a cell in the style of the cell, and how.
fn background_picture(source: &Source<'_>, style: &odf::Style) -> Option<(Picture, ImageFill)> {
    let image = style.properties.table.background_image.as_ref()?;
    let mode = match image.repeat.as_str() {
        "stretch" => ImageFill::Stretch,
        "no-repeat" => ImageFill::OriginalSize,
        _ => ImageFill::Tile(100),
    };
    Some((picture_at(source, &image.href)?, mode))
}

/// A picture of the package.
pub(super) fn picture_at(source: &Source<'_>, href: &str) -> Option<Picture> {
    let (path, bytes) = source.file(href)?;
    crate::picture::picture_of(path, bytes, super::objects::MAX_SIDE)
}

/// Gives the cells of a table of `desk:table` that a picture fills the
/// picture that their styles have, and to those with a tracked change the one
/// that filled them before it.
fn read_pictures(source: &Source<'_>, odf_table: &odf::Table, table: &mut Table) {
    let is_picture = |fill: &Option<CellFill>| matches!(fill, Some(CellFill::Image { .. }));
    let fill_with = |fill: &mut Option<CellFill>, read| match (&mut *fill, read) {
        (Some(CellFill::Image { picture, .. }), Some(read)) => *picture = read,
        _ => *fill = None,
    };
    let places = (0..table.rows()).flat_map(|r| (0..table.cols()).map(move |c| (r, c)));
    let (mut filled, mut tracked) = (Vec::new(), Vec::new());
    for (r, c) in places {
        let cell = table.cell(r, c);
        if is_picture(&cell.style.fill) {
            filled.push((r, c));
        }
        if cell
            .tracked
            .as_ref()
            .is_some_and(|t| is_picture(&t.style.fill))
        {
            tracked.push((r, c));
        }
    }
    for (r, c) in filled {
        let cell = odf_table.rows.get(r as usize);
        let cell = cell.and_then(|row| row.cells.get(c as usize));
        let style =
            cell.and_then(|cell| style_of(source, odf::Family::TableCell, cell.style.as_deref()));
        let read = style.and_then(|style| background_picture(source, style));
        fill_with(
            &mut table.cell_mut(r, c).style.fill,
            read.map(|(read, _)| read),
        );
    }
    for (r, c) in tracked {
        let Some(tracked) = &mut table.cell_mut(r, c).tracked else {
            continue;
        };
        let tracked = std::sync::Arc::make_mut(tracked);
        let image = source.fill_image(&super::changes::cell_change(tracked));
        let read = image.and_then(|image| picture_at(source, &image.href));
        fill_with(&mut tracked.style.fill, read);
    }
}

/// A table of the model from ODF.
pub(super) fn import_table(source: &Source<'_>, odf_table: &odf::Table) -> Table {
    let rows = odf_table.rows.len().max(1) as u32;
    let cols = odf_table.columns.len().max(1) as u32;
    // What Desk wrote, when the table still has the shape it had and its
    // parts agree with it: the JSON of a damaged file could name more
    // rows than it has cells, and the first cell read would panic.
    if let Some(mut table) = odf_table
        .desk
        .as_deref()
        .and_then(|d| serde_json::from_str::<Table>(d).ok())
        .filter(|t| t.rows() == rows && t.cols() == cols)
    {
        read_pictures(source, odf_table, &mut table);
        return table;
    }
    let locale = odf_locale(source);
    let mut table = Table::new(rows, cols);
    table.name = odf_table.name.clone().unwrap_or_default();
    // The columns from the right (W139).
    table.options.right_to_left = style_of(source, odf::Family::Table, odf_table.style.as_deref())
        .is_some_and(|s| s.properties.table.writing_mode == Some(odf::WritingMode::RlTb));
    let _ = table.set_header_rows(odf_table.header_rows.min(5) as u32);
    let _ = table.set_header_cols(odf_table.header_columns.min(5) as u32);
    // Tables of other programs have their fills on their cells, and what is
    // under the table shows through one that has none.
    table.style.header_row_fill = None;
    table.style.header_column_fill = None;
    table.style.footer_fill = None;
    table.style.body_fill = None;
    // They have their borders on their cells too.
    table.set_borders(
        Area {
            row: 0,
            col: 0,
            rows,
            cols,
        },
        desk_table::BorderSet::All,
        None,
    );
    let of_table = table.style.padding;
    for (c, column) in odf_table.columns.iter().enumerate() {
        if let Some(width) = style_of(source, odf::Family::TableColumn, column.style.as_deref())
            .and_then(|s| s.properties.table.column_width)
        {
            table.set_width(c as u32, thousandths(width).max(1000));
        }
    }
    let mut merges = Vec::new();
    let mut rules = super::rules::ReadRules::default();
    // The cells that the formula of another fills, which their values here
    // would keep it from filling.
    let mut filled = vec![false; rows as usize * cols as usize];
    for (r, row) in odf_table.rows.iter().enumerate() {
        let r = r as u32;
        if let Some(t) = style_of(source, odf::Family::TableRow, row.style.as_deref())
            .map(|s| &s.properties.table)
            && let Some(height) = t.row_height.or(t.min_row_height)
        {
            table.set_height(r, thousandths(height).max(1000));
        }
        for (c, cell) in row.cells.iter().enumerate() {
            let c = c as u32;
            if cell.covered || c >= cols {
                continue;
            }
            if cell.columns_spanned > 1 || cell.rows_spanned > 1 {
                merges.push(Area {
                    row: r,
                    col: c,
                    rows: cell.rows_spanned.min(rows - r),
                    cols: cell.columns_spanned.min(cols - c),
                });
            }
            // A paragraph that holds objects only is their place, which
            // the objects in the cells take (W106).
            let text = cell
                .paragraphs
                .iter()
                .filter(|p| !holds_objects_only(p))
                .map(odf::Paragraph::text)
                .collect::<Vec<_>>()
                .join("\n");
            let number = || {
                cell.value
                    .as_deref()
                    .and_then(|v| v.trim().parse::<f64>().ok())
            };
            let formula = cell
                .formula
                .as_deref()
                .and_then(|f| desk_formula::Formula::parse_odf(f).ok())
                .map(|f| {
                    let f = if cell.matrix.is_some() {
                        f
                    } else {
                        f.of_one_value()
                    };
                    f.to_string()
                });
            let place = |r: u32, c: u32| r as usize * cols as usize + c as usize;
            let is_filled = filled.get(place(r, c)) == Some(&true);
            if let Some((wide, high)) = cell.matrix.filter(|_| formula.is_some() && !is_filled) {
                for row in r..r.saturating_add(high).min(rows) {
                    let from = place(row, c);
                    let to = from + wide.min(cols - c) as usize;
                    filled
                        .iter_mut()
                        .take(to)
                        .skip(from)
                        .for_each(|f| *f = true);
                }
            }
            let content = if let Some(f) = formula {
                Content::Formula(f)
            } else if is_filled {
                Content::Empty
            } else {
                match cell.value_type.as_deref() {
                    Some("float" | "percentage" | "currency") => {
                        number().map_or(Content::Empty, |n| Content::Number(Num(n)))
                    }
                    Some("date") => cell
                        .value
                        .as_deref()
                        .and_then(parse_iso_date)
                        .map_or(Content::Empty, |d| Content::Date(Num(d))),
                    Some("time") => cell
                        .value
                        .as_deref()
                        .and_then(parse_iso_duration)
                        .map_or(Content::Empty, |d| Content::Duration(Num(d))),
                    Some("boolean") => Content::Bool(cell.value.as_deref() == Some("true")),
                    // The text of a cell whose format writes more.
                    Some("string") if cell.value.is_some() => {
                        Content::Text(RichText::Plain(cell.value.clone().unwrap_or_default()))
                    }
                    _ if text.is_empty() => Content::Empty,
                    _ => Content::Text(RichText::Plain(text)),
                }
            };
            let target = table.cell_mut(r, c);
            target.content = content;
            // Where all of its text links; the links of a text with several
            // come with its paragraphs.
            let mut spans = cell.paragraphs.iter().flat_map(|p| &p.spans);
            let link = spans.find_map(|span| span.link.as_deref());
            target.link = link.map(Into::into);
            match cell.value_type.as_deref() {
                Some("percentage") => {
                    target.format = Format::Percent {
                        decimals: None,
                        thousands: false,
                        negative: Default::default(),
                    }
                }
                Some("currency") => {
                    target.format = Format::Currency {
                        symbol: currency_symbol(cell.currency.as_deref(), &locale),
                        decimals: Some(2),
                        thousands: true,
                        negative: Default::default(),
                        accounting: false,
                    }
                }
                _ => {}
            }
            // A cell that takes one of some values has them as a menu.
            let menu = cell.validation.as_deref();
            let menu = menu.and_then(|name| source.menu(name, &locale));
            let takes = |menu: &desk_table::Choices| match target.content.constant() {
                Some(value) => menu.position(&value).is_some(),
                None => target.content.is_empty(),
            };
            if let Some(menu) = menu.filter(|menu| takes(menu)) {
                target.format = Format::PopUp(menu);
            }
            let Some(style) = style_of(source, odf::Family::TableCell, cell.style.as_deref())
                .or_else(|| {
                    let column = odf_table.columns.get(c as usize)?;
                    style_of(
                        source,
                        odf::Family::TableCell,
                        column.default_cell_style.as_deref(),
                    )
                })
            else {
                continue;
            };
            // LibreOffice keeps a date whose format writes no more than its
            // time as a length of thousands of days.
            let of_dates = matches!(target.content, Content::Date(_))
                || matches!(target.content, Content::Duration(length) if length.0 >= 1.0);
            if !target.format.is_control()
                && let Some(format) = source.format(style, of_dates, &locale)
            {
                // LibreOffice keeps a time of the day as the length since
                // midnight.
                if let Content::Duration(length) = target.content
                    && !matches!(format, Format::Duration { .. })
                {
                    target.content = Content::Date(length);
                }
                target.format = format;
            }
            if let Some(rules) = rules.of(source, style, (r, c)) {
                target.rules = rules;
            }
            let p = &style.properties;
            let t = &p.text;
            let look = &mut target.style;
            look.fill = match background_picture(source, style) {
                Some((picture, mode)) => Some(CellFill::Image {
                    picture,
                    mode,
                    tint: None,
                }),
                None => p.table.background.map(|c| CellFill::Color(rgba(c))),
            };
            look.v_align = match p.table.vertical_align.as_deref() {
                Some("middle") => VAlign::Middle,
                Some("bottom") => VAlign::Bottom,
                _ => VAlign::Top,
            };
            look.wrap = p.table.wrap_option.as_deref() != Some("no-wrap");
            look.inset = (p.table.padding)
                .map(|padding| thousandths(padding).min(desk_table::MAX_INSET))
                .filter(|inset| *inset != of_table);
            look.h_align = match p.paragraph.align {
                Some(odf::TextAlign::Start | odf::TextAlign::Left) => HAlign::Left,
                Some(odf::TextAlign::Center) => HAlign::Center,
                Some(odf::TextAlign::End | odf::TextAlign::Right) => HAlign::Right,
                Some(odf::TextAlign::Justify) => HAlign::Justify,
                None => HAlign::Auto,
            };
            let size = t.font_size.map_or(12.0, |size| size.0);
            look.text
                .change_letters(|letters| *letters = super::char_attrs(source, t, size));
            let tp = &p.table;
            table.set_h_border(r, c, model_border(tp.border_top));
            table.set_v_border(r, c, model_border(tp.border_left));
            let span_rows = cell.rows_spanned.max(1).min(rows - r);
            let span_cols = cell.columns_spanned.max(1).min(cols - c);
            for cc in c..c + span_cols {
                if tp.border_top.is_some() {
                    table.set_h_border(r, cc, model_border(tp.border_top));
                }
                if tp.border_bottom.is_some() {
                    table.set_h_border(r + span_rows, cc, model_border(tp.border_bottom));
                }
            }
            for rr in r..r + span_rows {
                if tp.border_left.is_some() {
                    table.set_v_border(rr, c, model_border(tp.border_left));
                }
                if tp.border_right.is_some() {
                    table.set_v_border(rr, c + span_cols, model_border(tp.border_right));
                }
            }
        }
    }
    for area in merges {
        let _ = table.merge(area, &locale);
    }
    table.settle_lines();
    table
}

/// A chart of the model as ODF.
pub(crate) fn export_chart(
    chart: &Chart,
    width: f64,
    height: f64,
    locale: &Locale,
) -> odf::ChartDocument {
    let class = match chart.kind {
        ChartKind::Column | ChartKind::StackedColumn | ChartKind::Bar | ChartKind::StackedBar => {
            "bar"
        }
        ChartKind::Line => "line",
        ChartKind::Area | ChartKind::StackedArea => "area",
        ChartKind::Pie => "circle",
        ChartKind::Donut => "ring",
        // A bubble chart goes to other programs as the scatter of its x
        // and y values; desk:chart keeps the sizes (W141).
        ChartKind::Scatter | ChartKind::Bubble => "scatter",
        ChartKind::Radar if chart.radar.style != RadarStyle::Line => "filled-radar",
        ChartKind::Radar => "radar",
        ChartKind::Mixed | ChartKind::TwoAxis => "bar",
    };
    let mut out = odf::ChartDocument {
        class: class.into(),
        width: Some(odf::Length(width)),
        height: Some(odf::Length(height)),
        title: chart.title.clone(),
        legend: chart.legend.then(|| "top".into()),
        horizontal: chart.kind.is_horizontal(),
        stacked: chart.kind.is_stacked(),
        percentage: chart.kind.is_stacked() && chart.value_axis.scale == Scale::Percent,
        three_d: chart.three_d,
        x_title: match chart.kind.has_x_values() {
            true => chart.x_axis.title.clone(),
            false => chart.category_axis.title.clone(),
        },
        y_title: chart.value_axis.title.clone(),
        cylinder: chart.three_d
            && chart.kind.has_bars()
            && chart.scene.bar_shape == BarShape::Cylinder,
        categories: (0..chart.category_count())
            .map(|c| chart.category_name(c).to_owned())
            .collect(),
        ..odf::ChartDocument::default()
    };
    let n = chart.series_count();
    let values = |s: usize| -> Vec<Option<f64>> {
        (0..chart.category_count())
            .map(|c| chart.value(s, c))
            .collect()
    };
    let mut written = Vec::new();
    if chart.kind.is_round() {
        // Other programs draw the values of one series as its slices, and
        // Desk the first value of each series.
        out.categories = (0..n).map(|s| chart.series_name(s).to_owned()).collect();
        out.series.push(odf::ChartSeries {
            name: chart.category_name(0).to_owned(),
            values: (0..n).map(|s| chart.value(s, 0)).collect(),
            ..odf::ChartSeries::default()
        });
    } else if chart.kind.has_x_values() {
        for ps in chart.point_series() {
            written.push((ps.y, Some(ps.x)));
            out.series.push(odf::ChartSeries {
                name: chart.series_name(ps.y).to_owned(),
                values: values(ps.y),
                x_values: Some(values(ps.x)),
                color: Some(odf_color(chart.style(ps.y).color())),
                ..odf::ChartSeries::default()
            });
        }
    } else {
        for s in 0..n {
            let class = match (chart.kind, chart.style(s).kind) {
                (ChartKind::Mixed | ChartKind::TwoAxis, desk_chart::SeriesKind::Line) => {
                    Some("line".to_owned())
                }
                (ChartKind::Mixed | ChartKind::TwoAxis, desk_chart::SeriesKind::Area) => {
                    Some("area".to_owned())
                }
                _ => None,
            };
            written.push((s, None));
            out.series.push(odf::ChartSeries {
                name: chart.series_name(s).to_owned(),
                class,
                values: values(s),
                color: Some(odf_color(chart.style(s).color())),
                ..odf::ChartSeries::default()
            });
        }
    }
    let (looks, series) = super::chart_looks::export(chart, locale, &written);
    out.looks = Some(looks);
    for (one, look) in out.series.iter_mut().zip(series) {
        one.look = Some(look);
    }
    out
}

/// A chart of the model from ODF: what Desk wrote of it, or what the
/// standard keeps.
pub(crate) fn import_chart(
    desk: Option<&str>,
    odf_chart: Option<&odf::ChartDocument>,
) -> Option<Chart> {
    // What Desk wrote, when its data has a value for each row and column.
    if let Some(chart) = desk
        .and_then(|d| serde_json::from_str::<Chart>(d).ok())
        .filter(|c| c.data.is_consistent())
    {
        let mut chart = chart;
        chart.upgrade();
        return Some(chart);
    }
    let source = odf_chart?;
    let kind = match (source.class.as_str(), source.horizontal, source.stacked) {
        ("bar", false, false) => ChartKind::Column,
        ("bar", false, true) => ChartKind::StackedColumn,
        ("bar", true, false) => ChartKind::Bar,
        ("bar", true, true) => ChartKind::StackedBar,
        ("line", ..) => ChartKind::Line,
        ("area", _, false) => ChartKind::Area,
        ("area", _, true) => ChartKind::StackedArea,
        ("circle", ..) => ChartKind::Pie,
        ("ring", ..) => ChartKind::Donut,
        ("radar" | "filled-radar", ..) => ChartKind::Radar,
        ("scatter" | "bubble", ..) => ChartKind::Scatter,
        _ => ChartKind::Column,
    };
    let mut chart = Chart::new(kind);
    chart.three_d = source.three_d && kind.has_3d();
    if source.cylinder && kind.has_bars() {
        chart.scene.bar_shape = BarShape::Cylinder;
    }
    match source.class.as_str() {
        "radar" => chart.radar.style = RadarStyle::Line,
        "filled-radar" => chart.radar.style = RadarStyle::Area,
        _ => {}
    }
    chart.title = source.title.clone();
    chart.legend = source.legend.is_some();
    let categories = source
        .series
        .iter()
        .map(|s| s.values.len())
        .max()
        .unwrap_or(0)
        .max(source.categories.len());
    let mut data = ChartData {
        rows: (0..categories)
            .map(|i| {
                source
                    .categories
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| (i + 1).to_string())
            })
            .collect(),
        cols: Vec::new(),
        values: vec![Vec::new(); categories],
    };
    let mut push = |name: String, values: &[Option<f64>]| {
        data.cols.push(name);
        for (i, row) in data.values.iter_mut().enumerate() {
            row.push(values.get(i).copied().flatten().map(Num));
        }
    };
    for s in &source.series {
        if kind == ChartKind::Scatter {
            let x = s
                .x_values
                .clone()
                .unwrap_or_else(|| (1..=s.values.len()).map(|i| Some(i as f64)).collect());
            push(format!("{} X", s.name), &x);
        }
        push(s.name.clone(), &s.values);
    }
    chart.data = data;
    let mut series = Vec::new();
    // Each slice is a series of Desk, and a category of ODF.
    chart.series_in_rows = kind.is_round();
    if let Some(one) = source.series.first().filter(|_| kind.is_round()) {
        for (s, color) in one.points.iter().enumerate() {
            let mut style = chart.style(s);
            if let Some(color) = color {
                style.fill = desk_chart::SeriesFill::Color(rgba(*color));
            }
            series.push(style);
        }
        chart.series = series;
        return Some(chart);
    }
    for (i, s) in source.series.iter().enumerate() {
        let index = if kind == ChartKind::Scatter {
            2 * i + 1
        } else {
            i
        };
        while series.len() <= index {
            series.push(chart.style(series.len()));
        }
        if let Some(c) = s.color {
            series[index].fill = desk_chart::SeriesFill::Color(rgba(c));
        }
    }
    chart.series = series;
    Some(chart)
}

/// The cell style of a part of a table style: its fill, its lines above,
/// below, left and right, the room in its cells and the look of its text.
fn template_cell_style(
    name: String,
    fill: Option<Rgba>,
    lines: [Line; 4],
    text: PartText,
    look: &TableStyle,
) -> odf::Style {
    let mut properties = odf::Properties::default();
    let [top, bottom, left, right] =
        lines.map(|line| odf_border(line.drawn()).or(Some(odf::Border::None)));
    let t = &mut properties.table;
    t.background = fill.map(odf_color);
    t.border_top = top;
    t.border_bottom = bottom;
    t.border_left = left;
    t.border_right = right;
    t.padding = Some(pt(look.padding));
    properties.text.font_family = Some(look.font.clone());
    properties.text.font_size = Some(pt(look.font_size));
    properties.text.color = Some(odf_color(text.color));
    properties.text.font_weight = Some(if text.bold { 700 } else { 400 });
    odf::Style {
        name,
        family: odf::Family::TableCell,
        properties,
        ..odf::Style::default()
    }
}

/// The table styles of a document, as the table templates of ODF and the
/// cell styles of their parts (PXV-14). Their names start with
/// `Desk_Table_Style_`, which no other style of Desk takes.
pub(crate) fn export_table_styles(document: &Document, out: &mut odf::TextDocument) {
    for (i, entry) in document.table_styles().iter().enumerate() {
        let s = &entry.look;
        let l = &s.lines;
        let prefix = format!("Desk_Table_Style_{}", i + 1);
        let mut part = |suffix: &str, fill: Option<Rgba>, lines, text| {
            let name = format!("{prefix}.{suffix}");
            out.styles
                .push(template_cell_style(name.clone(), fill, lines, text, s));
            Some(name)
        };
        let t = &s.texts;
        // The sides that are between two cells of a part have its gridlines,
        // and the others the outline and the lines between the parts.
        let across = |line: Line, top, bottom| [top, bottom, line, line];
        let body = [l.body_rows, l.body_rows, l.body_columns, l.body_columns];
        let down = [l.header_columns, l.header_columns, l.outline, l.separators];
        let template = odf::TableTemplate {
            name: entry.name.to_string(),
            first_row: part(
                "FirstRow",
                s.header_row_fill,
                across(l.header_rows, l.outline, l.separators),
                t.header_row,
            ),
            first_column: part("FirstColumn", s.header_column_fill, down, t.header_column),
            last_row: part(
                "LastRow",
                s.footer_fill,
                across(l.footer_rows, l.separators, l.outline),
                t.footer,
            ),
            even_rows: s
                .alternating
                .and_then(|c| part("EvenRows", Some(c), body, t.body)),
            body: part("Body", s.body_fill, body, t.body),
            default: document.table_styles().default_set() == Some(entry.id),
        };
        out.table_templates.push(template);
    }
}

/// The table styles of a file, from its table templates, in place of those
/// of the document (PXV-14). A style of the library keeps its identifier;
/// a file with none leaves the document with its own.
pub(super) fn import_table_styles(
    source: &Source<'_>,
    document: &mut Document,
) -> Result<(), crate::FilterError> {
    if source.table_templates.is_empty() {
        return Ok(());
    }
    let cell = |name: &Option<String>| {
        let name = name.as_deref()?;
        source
            .styles
            .iter()
            .find(|s| s.family == odf::Family::TableCell && s.name == name)
    };
    let mut entries: Vec<desk_model::TableStyleEntry> = Vec::new();
    let mut default = None;
    for template in &source.table_templates {
        if entries.iter().any(|e| *e.name == *template.name) {
            continue;
        }
        let fill = |name: &Option<String>| {
            cell(name).and_then(|s| s.properties.table.background.map(rgba))
        };
        let mut look = TableStyle::default();
        let s = &mut look;
        s.header_row_fill = fill(&template.first_row);
        s.header_column_fill = fill(&template.first_column);
        s.footer_fill = fill(&template.last_row);
        s.body_fill = fill(&template.body);
        s.alternating = fill(&template.even_rows);
        let body = cell(&template.body).or_else(|| cell(&template.first_row));
        if let Some(body) = body {
            let p = &body.properties;
            if let Some(font) = &p.text.font_family {
                s.font.clone_from(font);
            }
            if let Some(size) = p.text.font_size {
                s.font_size = thousandths(size).clamp(1_000, 1_638_000);
            }
            if let Some(padding) = p.table.padding {
                s.padding = thousandths(padding).min(desk_table::MAX_INSET);
            }
        }
        let line = |of: &Option<String>, side: fn(&odf::TableProperties) -> Option<odf::Border>| {
            // A part that the template does not have is as the body.
            let of = cell(of).or(body)?;
            model_border(side(&of.properties.table))
        };
        let text = |of: &Option<String>| {
            let of = cell(of).map(|style| &style.properties.text);
            PartText {
                color: of.and_then(|t| t.color).map_or(Rgba::BLACK, rgba),
                bold: of.and_then(|t| t.font_weight).is_some_and(|w| w >= 600),
            }
        };
        look.texts = PartTexts {
            header_row: text(&template.first_row),
            header_column: text(&template.first_column),
            footer: text(&template.last_row),
            body: text(&template.body),
        };
        look.lines = Lines::of([
            line(&template.first_row, |t| t.border_top),
            line(&template.first_row, |t| t.border_bottom),
            line(&template.body, |t| t.border_top),
            line(&template.body, |t| t.border_left),
            line(&template.first_row, |t| t.border_left),
            line(&template.first_column, |t| t.border_top),
            line(&template.last_row, |t| t.border_left),
        ]);
        let own = document
            .table_styles()
            .iter()
            .find(|e| *e.name == *template.name)
            .map(|e| e.id);
        let id = own.unwrap_or_else(|| document.new_id());
        if template.default {
            default = Some(id);
        }
        entries.push(desk_model::TableStyleEntry {
            id,
            name: template.name.as_str().into(),
            look,
        });
    }
    document.apply(desk_model::Op::SetTableStyles {
        styles: desk_model::TableStyles::from_entries(entries, default),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates_and_durations() {
        assert_eq!(iso_date(45_658.5), "2025-01-01T12:00:00");
        assert_eq!(parse_iso_date("2025-01-01T12:00:00"), Some(45_658.5));
        assert_eq!(iso_date(45_658.500_005), "2025-01-01T12:00:00.432");
        // The last instant of a day is the next day, not hour 24.
        assert_eq!(iso_date(45_658.999_999_999_9), "2025-01-02");
        assert_eq!(parse_iso_duration(&iso_duration(1.25)), Some(1.25));
        assert_eq!(parse_iso_duration("PT1H30M"), Some(1.5 / 24.0));
    }

    #[test]
    fn merged_cells_are_joined_in_the_language_of_the_document() {
        let mut source = odf::TextDocument::default();
        source.default_style.text.language = Some("pt".into());
        source.default_style.text.country = Some("BR".into());
        let locale = odf_locale(&source);
        let mut table = Table::new(1, 2);
        table.set_header_rows(0).unwrap();
        table.set_header_cols(0).unwrap();
        table.type_text(0, 0, "Preço", &locale);
        table.type_text(0, 1, "2,5", &locale);
        table
            .merge(desk_model::table::Area::between((0, 0), (0, 1)), &locale)
            .unwrap();
        assert_eq!(table.source_text(0, 0, &locale), "Preço\t2,5");
        // An undetermined language is none, as in the model.
        source.default_style.text.language = Some("und".into());
        let system = Locale::system();
        assert_eq!(odf_locale(&source), system);
    }
}

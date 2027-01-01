// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A document of ODF as a document of the model.

use desk_model::{
    ChartStyle, Document, DropCapStyle, Metadata, Op, ParagraphSpacing, TextSettings, TocLevel,
    TocSettings,
};
use desk_odf as odf;

use super::body::import_body;
use super::changes::Events;
use super::fields::merge_source;
use super::formats::{drop_cap_style, length};
use super::notes::note_settings;
use super::sheets::ChartSheets;
use super::source::Source;
use super::styles::{import_styles, move_tab_stops};
use super::text::Reader;
use super::tracked::{import_tracked, split_tracked};
use super::{changes, comments, masters, objects};
use crate::FilterError;

/// A word processing document from its ODF.
///
/// `charts` finds the cells that the charts of a spreadsheet show.
pub(super) fn import_text(
    source: &odf::TextDocument,
    charts: ChartSheets,
) -> Result<Document, FilterError> {
    let source = &Source {
        charts,
        ..Source::new(source)
    };
    let mut document = Document::new_word_processing();
    let default = document.styles().default_paragraph();
    let styles = import_styles(source, &mut document)?;
    let relative = source.tabs_relative_to_indent.unwrap_or(true);
    let reader = Reader {
        source,
        ids: &styles.ids,
        default,
        relative,
        marks: None,
    };
    let mut body = import_body(&reader, &mut document)?;
    // The marks of tracked changes came with the comments (W148).
    let (tracked, comments) = split_tracked(std::mem::take(&mut body.events));
    comments::import(&mut document, comments)?;
    if relative {
        move_tab_stops(&mut document)?;
    }

    masters::import_backgrounds(source, &mut document, &body)?;
    let parts = body.masters(source);
    let of_masters = masters::of_masters(source);
    let of_masters = Reader {
        source: &Source::new(&of_masters),
        ids: &styles.master_ids,
        default,
        relative,
        marks: None,
    };
    let mut setup = body.setup;
    masters::import_margins(&reader, &of_masters, &mut document, &parts, &mut setup)?;
    document.apply(Op::SetPageSetup { page: setup })?;

    // The objects, once the body and the pages they go on are there, and
    // the comments of their text (W149).
    let mut events = Events::new();
    let later = objects::import_objects(
        source,
        &mut document,
        &mut |document, paragraph, restarts| {
            reader.next(document, paragraph, restarts, &mut events)
        },
    )?;
    masters::import_objects(&of_masters, &mut document, &parts, &mut events)?;
    reader.events(&mut document, events)?;

    let settings = text_settings(&reader);
    document.apply(Op::SetTextSettings { settings })?;

    // Last, as the paragraphs that deletions took join the body, and what
    // came before finds paragraphs by their place in it (W148). Only the
    // deletions whose marks the body has are read.
    let of_body = Reader {
        marks: Some(&body.marks),
        ..reader
    };
    import_tracked(&of_body, &mut document, &body.taken_ids, tracked)?;
    masters::import_taken_backgrounds(source, &mut document, &body)?;
    // Then the objects that changes moved, with the paragraphs they were
    // at all there.
    objects::import_pins(&mut document, &later.pins)?;
    changes::import_moves(source, &mut document, &later.moved)?;
    // And the cells of tables that changes changed (REV-05).
    changes::import_cells(source, &mut document)?;

    let meta = &source.meta;
    document.apply(Op::SetMetadata {
        metadata: Metadata {
            title: meta.title.clone().unwrap_or_default(),
            author: meta
                .initial_creator
                .clone()
                .or_else(|| meta.creator.clone())
                .unwrap_or_default(),
            comments: meta.description.clone().unwrap_or_default(),
            keywords: meta.keywords.clone(),
        },
    })?;
    document.set_view(view_settings(&source.view));
    // Locked against editing (W027), as LibreOffice opens it read-only.
    document.set_locked(source.load_readonly == Some(true));
    Ok(document)
}

/// The settings of the text of a document.
fn text_settings(reader: &Reader<'_, '_>) -> TextSettings {
    let (source, ids) = (reader.source, reader.ids);
    let text = &source.text_settings;
    TextSettings {
        hyphenation: text.hyphenation.unwrap_or(true),
        ligatures: text.ligatures.unwrap_or(true),
        never_hyphenate: text
            .never_hyphenate
            .iter()
            .map(|w| w.to_lowercase())
            .collect(),
        spacing: if text.larger_spacing.unwrap_or(false) {
            ParagraphSpacing::Larger
        } else {
            ParagraphSpacing::Sum
        },
        notes: note_settings(text, &source.body, &source.notes_configuration),
        toc: TocSettings {
            levels: source
                .toc_levels
                .iter()
                .filter_map(|level| {
                    let find = |name: &str| ids.get(&(odf::Family::Paragraph, name)).copied();
                    let style = find(&level.style)?;
                    Some(TocLevel {
                        style,
                        entry: find(&level.entry).unwrap_or(reader.default),
                        page_number: level.page_number,
                    })
                })
                .collect(),
            page_links: source.toc_levels.iter().any(|l| l.link),
        },
        links_inactive: text.links_inactive.unwrap_or(false),
        merge_source: merge_source(text),
        merge_populate: text.merge_populate.clone(),
        merge_closest: text.merge_closest.unwrap_or(true),
        // The styles suggested, by name (W101).
        bookmark_suggestions: text.bookmark_suggestions.as_ref().map(|names| {
            names
                .iter()
                .filter_map(|name| ids.get(&(odf::Family::Paragraph, name.as_str())).copied())
                .collect()
        }),
        // Paused, the document says it tracks none (W148).
        tracking: if source.track_changes {
            desk_model::Tracking::On
        } else if text.tracking_paused {
            desk_model::Tracking::Paused
        } else {
            desk_model::Tracking::Off
        },
        guides: fixed_guides(&text.guides),
        drop_cap_styles: text.drop_cap_styles.as_ref().map_or_else(
            || DropCapStyle::library().to_vec(),
            |styles| styles.iter().filter_map(|s| drop_cap_style(s)).collect(),
        ),
        chart_styles: text
            .chart_styles
            .as_ref()
            .map(|styles| {
                let mut kept: Vec<ChartStyle> = Vec::new();
                let styles = styles.iter().enumerate();
                let read = |(place, line): (usize, &String)| chart_style(source, place, line);
                for style in styles.filter_map(read) {
                    // Charts name their style.
                    if kept.iter().all(|own| own.name != style.name) {
                        kept.push(style);
                    }
                }
                kept
            })
            .filter(|styles| !styles.is_empty())
            .unwrap_or_else(ChartStyle::library),
        custom_formats: text
            .custom_formats
            .iter()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect(),
        author_colors: text
            .author_colors
            .iter()
            .filter_map(|line| author_color(line))
            .collect(),
    }
}

/// How a document showed, from the view settings of LibreOffice: the
/// zoom, how many pages side by side, and Desk's outline (INT-08, DOC-16).
fn view_settings(view: &odf::ViewSettings) -> Option<desk_model::ViewSettings> {
    if view.is_empty() {
        return None;
    }
    let zoom = match view.zoom_type {
        Some(2) => desk_model::ViewZoom::FitPage,
        Some(1 | 3 | 4) => desk_model::ViewZoom::FitWidth,
        _ => desk_model::ViewZoom::Percent(
            view.zoom_factor
                .and_then(|f| u16::try_from(f).ok())
                .filter(|f| *f > 0)
                .unwrap_or(100),
        ),
    };
    Some(desk_model::ViewSettings {
        zoom,
        two_pages: view.columns.is_some_and(|c| c >= 2),
        outline: view.outline.unwrap_or(false),
        outline_options: desk_model::OutlineOptions {
            levels: view
                .outline_levels
                .and_then(|l| u8::try_from(l).ok())
                .filter(|l| (1..=desk_model::MAX_OUTLINE_LEVEL).contains(l)),
            first_line: view.outline_first_line.unwrap_or(false),
            thumbnails: view.outline_thumbnails.unwrap_or(false),
        },
        markup: view
            .markup
            .as_deref()
            .and_then(desk_model::Markup::from_key)
            .unwrap_or_default(),
    })
}

/// A chart style of the `ChartStyles` item of the settings (W080): its name and
/// its look as JSON, as `desk:chart` keeps a chart. An older file has the fills
/// and the text alone, and no name, for which the style takes its place.
fn chart_style(source: &Source<'_>, place: usize, line: &str) -> Option<ChartStyle> {
    use desk_model::chart::{Chart, ChartLook};
    let mut value: serde_json::Value = serde_json::from_str(line).ok()?;
    let mut take = |key: &str| value.get_mut(key).map(serde_json::Value::take);
    let chart = match take("look") {
        Some(look) => serde_json::from_value(look).ok()?,
        None => {
            let fills = serde_json::from_value(take("fills")?).ok()?;
            let mut chart = Chart::from(ChartLook::of_fills(fills)?);
            let text = take("text").and_then(|text| serde_json::from_value(text).ok());
            chart.text = text.unwrap_or_default();
            chart
        }
    };
    let look = objects::chart_look(source, place, chart)?;
    let name = value.get("name").and_then(|name| name.as_str());
    let name = name.map_or_else(|| format!("Chart Style {}", place + 1), str::to_owned);
    let name = name.into();
    Some(ChartStyle { name, look })
}

/// The guides fixed on the pages, from the settings of the document
/// (OBJ-28): `h` or `v`, the distance from the edge of the paper, and the
/// page from 1, which a guide on every page has not. One that cannot be
/// read is left out.
pub(super) fn fixed_guides(guides: &[String]) -> Vec<desk_model::FixedGuide> {
    let mut out: Vec<desk_model::FixedGuide> = guides
        .iter()
        .filter_map(|g| {
            let mut words = g.split_whitespace();
            let vertical = match words.next()? {
                "v" => true,
                "h" => false,
                _ => return None,
            };
            let at = length(odf::Length::parse(words.next()?)?);
            let page = match words.next() {
                // A number no document reaches is left out: guides are
                // counted on when a page or a sheet comes in before them.
                Some(page) => Some(u32::from(page.parse::<u16>().ok()?.checked_sub(1)?)),
                None => None,
            };
            Some(desk_model::FixedGuide { page, vertical, at })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A line of the `AuthorColors` item of `settings.xml`: a JSON object
/// with `author` and `color`, the name of one of the ten colours (W150).
fn author_color(line: &str) -> Option<(String, desk_model::AuthorColor)> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let author = value.get("author")?.as_str()?;
    let color = desk_model::AuthorColor::from_key(value.get("color")?.as_str()?)?;
    (!author.is_empty()).then(|| (author.to_owned(), color))
}

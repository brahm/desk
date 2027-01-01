// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A document of the model as a document of ODF.

use std::collections::{HashMap, HashSet};

use desk_model::{
    CharAttrs, ChartStyle, Document, DropCapStyle, Field, LabelFollow, Layout, Length, MarginKind,
    MarginPages, MarginPlace, NodeId, PageSetup, ParaAttrs, ParagraphSpacing, Section, Start,
    Style, StyleId, TocScope,
};
use desk_odf as odf;

use super::automatic::Automatic;
use super::captures::export_captures;
use super::fields::{num_format, odf_merge_source};
use super::formats::{TextFills, odf_drop_cap_style, odf_length, text_properties};
use super::lists::{ListOverrides, StoryLists, odf_list_style};
use super::notes::{NoteRefs, notes_configuration, odf_note_settings};
use super::source::DEFAULT_STYLE;
use super::stories::{InBody, Stories};
use super::text::{odf_hyphenate, odf_name, odf_paragraph_properties};
use super::tracked::Track;
use super::{changes, comments, links, objects, sheets, slides, stories};
use crate::sections;

/// The body of a page layout document, which has none of its own: as
/// many empty paragraphs as it has pages, each but the first after a page
/// break, so that other programs show its pages (INT-03).
fn page_layout_body(out: &mut odf::TextDocument, automatic: &mut Automatic, pages: u32) {
    out.text_settings.layout_pages = Some(pages);
    let mut first = out.body.first().cloned().unwrap_or_default();
    first.spans.clear();
    first.frames.clear();
    let name = "DeskPage".to_owned();
    let mut style = odf::Style {
        name: name.clone(),
        family: odf::Family::Paragraph,
        parent: first.style.clone(),
        ..odf::Style::default()
    };
    if let Some(base) = automatic.get(
        odf::Family::Paragraph,
        first.style.as_deref().unwrap_or_default(),
    ) {
        style.parent.clone_from(&base.parent);
        style.properties = base.properties.clone();
    }
    style.properties.paragraph.break_before = Some(odf::Break::Page);
    automatic.push(style);
    let frames = std::mem::take(&mut out.body[0].frames);
    out.body.truncate(1);
    out.body[0].frames = frames;
    for _ in 1..pages.max(1) {
        out.body.push(odf::Paragraph {
            style: Some(name.clone()),
            ..first.clone()
        });
    }
}

/// The sections that start a master page of their own, in order, each
/// with the index of the paragraph that starts it and whether it has
/// headers and footers of its own: those with their own headers and
/// footers, and those whose pages differ from those of the master page
/// in effect, by their background (W098) or the format of their numbers
/// (W094), which other programs would otherwise show.
fn master_sections(document: &Document) -> Vec<(usize, NodeId, bool)> {
    let mut out = Vec::new();
    let mut shown = (
        document.section_background(None),
        document.page_setup().section.number_format,
    );
    for (index, paragraph) in document.body().iter().enumerate().skip(1) {
        if let Some(Some(start)) = &paragraph.attrs().start
            && let Start::Section(section, _) = &**start
        {
            let own = (
                document.section_background(Some(paragraph.id())),
                section.number_format,
            );
            if section.own_margins || own != shown {
                out.push((index, paragraph.id(), section.own_margins));
                shown = own;
            }
        }
    }
    out
}

/// The names of the master pages of the sections that start one, by the
/// paragraph that starts each (EST-16, W098).
fn section_masters(document: &Document) -> HashMap<NodeId, String> {
    master_sections(document)
        .into_iter()
        .enumerate()
        .map(|(n, (_, id, _))| (id, format!("Desk{}", n + 1)))
        .collect()
}

/// The sections that start a master page without headers and footers of
/// their own (W098), each with the section whose headers, footers and
/// master objects its master page copies.
pub(super) fn background_masters(document: &Document) -> HashMap<NodeId, Option<NodeId>> {
    master_sections(document)
        .into_iter()
        .filter(|(_, _, own)| !own)
        .map(|(index, id, _)| (id, document.headers_section(index)))
        .collect()
}

/// The headers and footers of a document in its master pages, the first
/// section's in "Standard" and those of later sections in their own,
/// with the automatic styles of their direct formatting.
fn export_margins(stories: &mut Stories<'_>, out: &mut odf::TextDocument) {
    let document = stories.document;
    let setup = document.page_setup();
    // What fills the pages of each section (W098).
    let mut backgrounds: HashMap<Option<NodeId>, odf::PageFill> = HashMap::new();
    for (section, fill) in document.section_backgrounds() {
        backgrounds.insert(section, stories.fills.page_fill(fill));
    }
    let mut part = |margins: &desk_model::HeadersFooters,
                    place: MarginPlace,
                    shown: bool|
     -> Option<odf::HeaderFooter> {
        let empty = place.fields().iter().all(|&f| margins.is_field_empty(f));
        if empty && (place.pages != MarginPages::Default || !shown) {
            return None;
        }
        // Its three fields (W096).
        let mut fields: [Vec<odf::Paragraph>; 3] = Default::default();
        for (field, out) in place.fields().into_iter().zip(&mut fields) {
            *out = stories.story(margins.get(field), &mut Track::new(document));
        }
        let [mut left, centre, right] = fields;
        if left.is_empty() && centre.is_empty() && right.is_empty() {
            left.push(odf::Paragraph {
                style: Some(stories.names[&document.styles().default_paragraph()].clone()),
                ..odf::Paragraph::default()
            });
        }
        Some(odf::HeaderFooter {
            display: shown,
            paragraphs: left,
            centre,
            right,
        })
    };
    let header = |pages| MarginPlace::new(MarginKind::Header, pages);
    let footer = |pages| MarginPlace::new(MarginKind::Footer, pages);
    let mut master = |margins: &desk_model::HeadersFooters| odf::MasterPage {
        header: part(margins, header(MarginPages::Default), setup.headers),
        header_first: part(margins, header(MarginPages::First), setup.headers),
        header_left: part(margins, header(MarginPages::Left), setup.headers),
        footer: part(margins, footer(MarginPages::Default), setup.footers),
        footer_first: part(margins, footer(MarginPages::First), setup.footers),
        footer_left: part(margins, footer(MarginPages::Left), setup.footers),
        objects: Vec::new(),
        background: None,
        match_previous: false,
        weight: odf::Weight::default(),
        num_format: None,
    };
    out.master = master(document.headers_footers());
    out.master.background = backgrounds.remove(&None);
    out.master.num_format = num_format(setup.section.number_format);
    let mut masters: Vec<(NodeId, String)> = section_masters(document).into_iter().collect();
    masters.sort_by_key(|(_, name)| name[4..].parse::<usize>().unwrap_or(0));
    let copies = background_masters(document);
    out.masters = masters
        .into_iter()
        .map(|(id, name)| {
            // A section with only a background of its own copies the
            // headers and footers it shows (W098).
            let copied = copies.get(&id);
            let margins = copied.copied().unwrap_or(Some(id));
            let mut page = master(document.section_headers_footers(margins));
            page.match_previous = copied.is_some();
            page.background = backgrounds.remove(&Some(id));
            page.num_format = document
                .body()
                .iter()
                .position(|p| p.id() == id)
                .and_then(|index| num_format(document.section_at(index).1.number_format));
            (name, page)
        })
        .collect();
}

fn odf_view(view: desk_model::ViewSettings) -> odf::ViewSettings {
    let (zoom_type, factor) = match view.zoom {
        desk_model::ViewZoom::Percent(p) => (0, i16::try_from(p).unwrap_or(100)),
        desk_model::ViewZoom::FitPage => (2, 100),
        desk_model::ViewZoom::FitWidth => (3, 100),
    };
    odf::ViewSettings {
        zoom_type: Some(zoom_type),
        zoom_factor: Some(factor),
        columns: Some(if view.two_pages { 2 } else { 1 }),
        outline: Some(view.outline),
        outline_levels: view.outline_options.levels.map(i16::from),
        outline_first_line: Some(view.outline_options.first_line),
        outline_thumbnails: Some(view.outline_options.thumbnails),
        // Written only when it is not the markup every document opens in.
        markup: (view.markup != desk_model::Markup::Markup).then(|| view.markup.key().to_owned()),
    }
}

/// Builds an ODF text document from a document.
pub fn export(document: &Document) -> odf::TextDocument {
    let document = &*links::named(document);
    let settings = document.text_settings();
    let names = style_names(document);
    let mut out = odf::TextDocument {
        text_settings: text_settings(document, &names),
        notes_configuration: notes_configuration(settings.notes),
        view: document.view().map(odf_view).unwrap_or_default(),
        load_readonly: document.is_locked().then_some(true),
        ..odf::TextDocument::default()
    };
    let comments = comments::export(document);
    let mut stories = Stories {
        document,
        names: &names,
        comments: &comments,
        automatic: Automatic::default(),
        prefixes: stories::BODY,
        pictures: Vec::new(),
        fills: TextFills::new(),
        lists: ListOverrides::new(document, &names),
    };
    export_styles(&mut stories, &mut out);
    export_body(&mut stories, &mut out);
    out.sheets = sheets::bodies(document);
    out.slides = slides::bodies(document);
    stories.prefixes = stories::OBJECTS;
    let mut stories = objects::export_objects(stories, &mut out);
    // A presentation keeps its pages as slides, not as page breaks, and a
    // spreadsheet has none.
    if let Some(pages) = document
        .page_setup()
        .layout_pages
        .filter(|&pages| pages > 0 && out.slides.is_none())
    {
        page_layout_body(&mut out, &mut stories.automatic, pages);
    }
    out.automatic_styles = std::mem::take(&mut stories.automatic).into_styles();
    let frame = |style: &odf::Style| style.family == odf::Family::Graphic;
    if (out.automatic_styles.iter()).any(|style| style.parent.as_deref() == Some(objects::FRAME))
        && !(out.styles.iter()).any(|style| frame(style) && style.name == objects::FRAME)
    {
        out.styles.push(odf::Style {
            name: objects::FRAME.into(),
            family: odf::Family::Graphic,
            ..odf::Style::default()
        });
    }
    // The letters of a section or of a box take the way of its columns in
    // LibreOffice unless a style says theirs (PXV-60).
    let sections = out.section_styles.iter().map(|style| style.writing_mode);
    let mut boxes = document.objects().iter().filter_map(|o| o.text_box());
    if sections
        .flatten()
        .any(|mode| mode == odf::WritingMode::RlTb)
        || boxes.any(|text| text.placed_columns().reversed)
    {
        let mode = &mut out.default_style.paragraph.writing_mode;
        mode.get_or_insert(odf::WritingMode::LrTb);
    }
    stories.prefixes = stories::MARGINS;
    export_margins(&mut stories, &mut out);
    stories.prefixes = stories::MASTER_OBJECTS;
    let stories = objects::export_master_objects(stories, &section_masters(document), &mut out);
    out.master_styles = stories.automatic.into_styles();
    // Both files give the automatic list styles of the items they hold.
    let overridden =
        |m: &&odf::ListMember| document.is_presentation() || m.style_override.is_some();
    if out.master_list_members().iter().any(overridden) {
        out.master_list_styles.clone_from(&stories.lists.styles);
    }
    out.automatic_list_styles = stories.lists.styles;
    let mut pictures = stories.pictures;
    stories.fills.finish(&mut out, &mut pictures);
    out.pictures = pictures;
    export_page(document.page_setup(), &mut out);
    out.meta = odf_meta(document.metadata());
    // Last, as it joins paragraphs whose breaks deletions took (W148).
    out.tracked_changes = changes::export_all(&mut out, document);
    out.track_changes = document.text_settings().tracking == desk_model::Tracking::On;
    out.captures = export_captures(document);
    out
}

/// The name in the file of each style of a document.
fn style_names(document: &Document) -> HashMap<StyleId, String> {
    let styles = document.styles();
    let default = styles.default_paragraph();
    let mut names: HashMap<StyleId, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for style in styles.iter() {
        let name = if style.id() == default {
            DEFAULT_STYLE.to_owned()
        } else {
            let mut name = odf_name(style.name());
            let base = name.clone();
            let mut n = 2;
            while name == DEFAULT_STYLE || taken.contains(&name) {
                name = format!("{base}_{n}");
                n += 1;
            }
            name
        };
        taken.insert(name.clone());
        names.insert(style.id(), name);
    }
    // The object styles, as graphic styles named for their kind and
    // name, as two kinds may have styles of one name (MOD-04).
    for style in document.object_styles().iter() {
        let base = odf_name(&format!("{} {}", style.kind.name(), style.name));
        let mut name = base.clone();
        let mut n = 2;
        while taken.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        taken.insert(name.clone());
        names.insert(style.id, name);
    }

    names
}

/// The settings of the text of a document.
fn text_settings(document: &Document, names: &HashMap<StyleId, String>) -> odf::TextSettings {
    let settings = document.text_settings();
    let merge = odf_merge_source(settings.merge_source.as_ref());
    odf::TextSettings {
        hyphenation: (!settings.hyphenation).then_some(false),
        ligatures: (!settings.ligatures).then_some(false),
        never_hyphenate: settings.never_hyphenate.iter().cloned().collect(),
        // Other programs add the two spaces between paragraphs, so a
        // document that does not say takes the sum (FMT-15).
        larger_spacing: Some(settings.spacing == ParagraphSpacing::Larger),
        links_inactive: settings.links_inactive.then_some(true),
        merge_kind: merge.0,
        merge_source: merge.1,
        merge_table: merge.2,
        merge_populate: settings.merge_populate.clone(),
        merge_closest: (!settings.merge_closest).then_some(false),
        bookmark_suggestions: settings.bookmark_suggestions.as_ref().map(|styles| {
            styles
                .iter()
                .filter_map(|id| names.get(id).cloned())
                .collect()
        }),
        tracking_paused: settings.tracking == desk_model::Tracking::Paused,
        guides: settings.guides.iter().map(fixed_guide).collect(),
        // Only when they are not those of a new document.
        drop_cap_styles: (settings.drop_cap_styles != DropCapStyle::library()).then(|| {
            settings
                .drop_cap_styles
                .iter()
                .map(odf_drop_cap_style)
                .collect()
        }),
        chart_styles: (settings.chart_styles != ChartStyle::library())
            .then(|| settings.chart_styles.iter().map(odf_chart_style).collect()),
        custom_formats: settings
            .custom_formats
            .iter()
            .filter_map(|f| serde_json::to_string(f).ok())
            .collect(),
        author_colors: settings
            .author_colors
            .iter()
            .filter_map(|(author, color)| {
                serde_json::to_string(&serde_json::json!({
                    "author": author,
                    "color": color.key(),
                }))
                .ok()
            })
            .collect(),
        ..odf_note_settings(settings.notes)
    }
}

/// The styles of a document, with their keys and those of its tables of
/// contents.
fn export_styles(stories: &mut Stories<'_>, out: &mut odf::TextDocument) {
    let (document, names) = (stories.document, stories.names);
    let (settings, styles) = (document.text_settings(), document.styles());
    let default = styles.default_paragraph();
    out.toc_levels = settings
        .toc
        .levels
        .iter()
        .map(|level| odf::TocLevel {
            style: names[&level.style].clone(),
            entry: names[&level.entry].clone(),
            page_number: level.page_number,
            link: settings.toc.page_links && level.page_number,
        })
        .collect();
    for style in styles.iter() {
        if let Some(key) = style.shortcut() {
            out.style_shortcuts.push(odf::StyleShortcut {
                key,
                family: match style.family() {
                    desk_model::StyleFamily::Paragraph => odf::Family::Paragraph,
                    desk_model::StyleFamily::Character => odf::Family::Text,
                    desk_model::StyleFamily::List => odf::Family::List,
                },
                style: names[&style.id()].clone(),
            });
        }
    }
    out.style_shortcuts.sort_by_key(|s| s.key);
    for style in styles.iter() {
        let name = names[&style.id()].clone();
        let display_name = (name != style.name()).then(|| style.name().to_owned());
        out.styles.push(match style {
            Style::List(l) => {
                out.list_styles
                    .push(odf_list_style(l, name, &mut stories.pictures));
                continue;
            }
            Style::Paragraph(p) => odf::Style {
                name,
                display_name,
                family: odf::Family::Paragraph,
                parent: p.parent.map(|id| names[&id].clone()),
                next: p.next.map(|id| names[&id].clone()),
                list_style: p
                    .paragraph
                    .list_style
                    .map(|list| list.map_or_else(String::new, |id| names[&id].clone())),
                master_page: None,
                properties: odf::Properties {
                    paragraph: odf_paragraph_properties(
                        &p.paragraph,
                        &styles.resolve_paragraph(p.id, &ParaAttrs::default()),
                        p.id == default,
                    ),
                    text: odf::TextProperties {
                        hyphenate: odf_hyphenate(p.paragraph.hyphenate, settings.hyphenation).0,
                        desk_hyphenate: odf_hyphenate(p.paragraph.hyphenate, settings.hyphenation)
                            .1,
                        ..text_properties(
                            &p.character,
                            &styles.resolve_character(p.id, None, &CharAttrs::default()),
                            &mut stories.fills,
                        )
                    },
                    ..Default::default()
                },
            },
            Style::Character(c) => odf::Style {
                name,
                display_name,
                family: odf::Family::Text,
                parent: c.parent.map(|id| names[&id].clone()),
                next: None,
                list_style: None,
                master_page: None,
                properties: odf::Properties {
                    paragraph: odf::ParagraphProperties::default(),
                    text: text_properties(
                        &c.character,
                        &styles.resolve_character(default, Some(c.id), &CharAttrs::default()),
                        &mut stories.fills,
                    ),
                    ..Default::default()
                },
            },
        });
    }
}

/// The text of the body with its sections, and the notes it refers to.
fn export_body(stories: &mut Stories<'_>, out: &mut odf::TextDocument) {
    let document = stories.document;
    let mut marks: HashMap<NodeId, String> = HashMap::new();
    for paragraph in document.body().iter() {
        for run in paragraph.runs() {
            if let Some(Some(Field::PageOf { paragraph })) = &run.attrs.field {
                let n = marks.len() + 1;
                marks
                    .entry(*paragraph)
                    .or_insert_with(|| format!("_Toc{n}"));
            }
        }
    }
    let mut note_refs = NoteRefs {
        document,
        order: Vec::new(),
        numbered: 0,
        marks,
    };
    let setup = document.page_setup();
    let mut lists = StoryLists::new(document, document.body().iter());
    // The tracked change open past the break of the paragraph before.
    let mut tracked = Track::new(document);
    // The master pages of the sections with headers and footers of their
    // own, by the paragraph that starts each (EST-16).
    let masters = section_masters(document);
    // A spreadsheet and a presentation have no text: their body is their
    // sheets or their slides (SF-13).
    let text = (!document.is_spreadsheet() && !document.is_presentation())
        .then(|| document.body().iter())
        .into_iter()
        .flatten();
    for (index, paragraph) in text.enumerate() {
        // The layouts and sections, as section styles: the first one when it
        // is not the plain one, and each one that starts at a paragraph.
        let start = paragraph
            .attrs()
            .start
            .clone()
            .flatten()
            .map(|s| *s)
            .or_else(|| {
                (index == 0
                    && (setup.section != Section::default() || setup.layout != Layout::default()))
                .then_some(Start::Section(setup.section, setup.layout))
            });
        let section_name = start.map(|start| {
            let name = format!("Sect{}", out.section_styles.len() + 1);
            let section = match &start {
                Start::Section(section, _) => Some(section),
                Start::Layout(_) => None,
            };
            out.section_styles.push(sections::section_style(
                name.clone(),
                setup,
                start.layout(),
                section,
            ));
            name
        });
        let body = InBody {
            notes: &mut note_refs,
            first_number: setup.section.first_number.filter(|_| index == 0),
        };
        let mut written = stories.paragraph(paragraph, &mut tracked, Some(body));
        // A section with headers and footers of its own starts its master
        // page, which the style of the paragraph names.
        if let Some(master) = masters.get(&paragraph.id()) {
            let own = with_master(&stories.automatic, written.style.as_deref(), master);
            let [prefix, _] = stories.prefixes;
            written.style = Some(stories.automatic.add(prefix, own));
        }
        written.list = stories.member(&mut lists, paragraph);
        written.section = section_name;
        written.marks = note_refs
            .marks
            .get(&paragraph.id())
            .cloned()
            .into_iter()
            .collect();
        let toc = paragraph.attrs().toc_entry.flatten();
        written.toc = toc.is_some();
        written.toc_scope = toc.map(|entry| {
            match entry.scope {
                TocScope::Document => "document",
                TocScope::Section => "section",
                TocScope::NextTable => "next",
            }
            .into()
        });
        out.body.push(written);
    }
    // The text of each note, in the note that the body holds (EST-13).
    let mut bodies: HashMap<String, Vec<odf::Paragraph>> = HashMap::new();
    for (n, id) in note_refs.order.iter().enumerate() {
        let note = document.notes().get(*id).expect("the body refers to it");
        let paragraphs = stories.story(&note.paragraphs, &mut Track::new(document));
        bodies.insert(format!("ftn{}", n + 1), paragraphs);
    }
    for span in out.body.iter_mut().flat_map(|p| p.spans.iter_mut()) {
        if let Some(odf::Field::Note(note)) = &mut span.field
            && let Some(body) = note.id.as_ref().and_then(|id| bodies.remove(id))
        {
            note.body = body;
        }
    }
}

/// The style of a paragraph that starts a master page: that of the
/// paragraph, `named`, with the master page.
fn with_master(automatic: &Automatic, named: Option<&str>, master: &str) -> odf::Style {
    let named = named.unwrap_or_default();
    let own = automatic.get(odf::Family::Paragraph, named).cloned();
    odf::Style {
        master_page: Some(master.to_owned()),
        ..own.unwrap_or_else(|| odf::Style {
            family: odf::Family::Paragraph,
            parent: Some(named.to_owned()),
            ..odf::Style::default()
        })
    }
}

/// The paper of a document, its margins and the room of its headers and
/// footers.
fn export_page(page: &PageSetup, out: &mut odf::TextDocument) {
    out.page_layout = odf::PageLayout {
        width: Some(odf_length(page.width)),
        height: Some(odf_length(page.height)),
        margin_top: Some(odf_length(page.margin_top)),
        margin_bottom: Some(odf_length(page.margin_bottom)),
        margin_left: Some(odf_length(page.margin_left)),
        margin_right: Some(odf_length(page.margin_right)),
        mirrored: page.facing_pages.then_some(true),
        columns: None,
        header: None,
        footer: None,
        // Vertical text (W071).
        writing_mode: page.vertical.then(|| "tb-rl".to_owned()),
    };
    // The margin of ODF is above the header, whose height takes the rest
    // of the margin of the body (EST-12).
    let room = |body: Length, edge: Length| odf::HeaderFooterStyle {
        min_height: Some(odf_length(Length::from_pt((body - edge).to_pt().max(0.0)))),
        spacing: Some(odf::Length(0.0)),
    };
    let default = PageSetup::DEFAULT_HEADER_MARGIN;
    if out.master.header.as_ref().is_some_and(|h| h.display) {
        out.page_layout.margin_top = Some(odf_length(page.header_margin.min(page.margin_top)));
        out.page_layout.header = Some(room(page.margin_top, page.header_margin));
    } else if page.header_margin != default {
        out.text_settings.header_margin = Some(odf_length(page.header_margin).to_string());
    }
    if out.master.footer.as_ref().is_some_and(|f| f.display) {
        out.page_layout.margin_bottom =
            Some(odf_length(page.footer_margin.min(page.margin_bottom)));
        out.page_layout.footer = Some(room(page.margin_bottom, page.footer_margin));
    } else if page.footer_margin != default {
        out.text_settings.footer_margin = Some(odf_length(page.footer_margin).to_string());
    }
}

/// What a document says of itself.
fn odf_meta(meta: &desk_model::Metadata) -> odf::Meta {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    odf::Meta {
        title: some(&meta.title),
        subject: None,
        description: some(&meta.comments),
        keywords: meta.keywords.clone(),
        initial_creator: some(&meta.author),
        creator: some(&meta.author),
        generator: Some(format!("Desk/{}", env!("CARGO_PKG_VERSION"))),
    }
}

/// A chart style as a line of the `ChartStyles` item.
fn odf_chart_style(style: &ChartStyle) -> String {
    serde_json::json!({ "name": &*style.name, "look": style.look }).to_string()
}

/// A guide as the settings and the page templates keep it: how it runs,
/// where, and its page from 1.
pub(super) fn fixed_guide(guide: &desk_model::FixedGuide) -> String {
    let kind = if guide.vertical { "v" } else { "h" };
    let at = odf_length(guide.at);
    match guide.page {
        Some(page) => format!("{kind} {at} {}", page + 1),
        None => format!("{kind} {at}"),
    }
}

/// What follows a list label, from `text:label-followed-by`.
pub(super) fn follow(value: Option<&str>) -> LabelFollow {
    match value {
        Some("space") => LabelFollow::Space,
        Some("nothing") => LabelFollow::Nothing,
        _ => LabelFollow::Tab,
    }
}

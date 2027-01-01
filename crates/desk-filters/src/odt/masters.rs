// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The master pages of a text document of ODF: the headers, the footers,
//! the objects and the background of each section.

use std::collections::HashMap;

use desk_model::{
    Document, Fill, MarginField, MarginKind, MarginPages, MarginPlace, NodeId, Op, PageSetup,
    Paragraph, Section, Start,
};
use desk_odf as odf;

use super::body::{Body, first_master};
use super::changes::{self, Events};
use super::formats::{length, page_fill};
use super::lists::ListRestarts;
use super::objects;
use super::source::Source;
use super::text::Reader;
use crate::FilterError;

/// The master pages of some sections, by the paragraph that starts each.
type Parts<'a, 'f> = &'a [(Option<NodeId>, &'f odf::MasterPage)];

/// What the texts and the objects of the master pages of a file are read
/// from: their automatic styles are those of styles.xml.
pub(super) fn of_masters(source: &odf::TextDocument) -> odf::TextDocument {
    // The pictures, the charts and the equations of their objects, when they
    // have any (EST-12).
    let drawn = std::iter::once(&source.master)
        .chain(source.masters.iter().map(|(_, page)| page))
        .any(|page| {
            !page.objects.is_empty() || page.paragraphs().any(|p| p.objects().next().is_some())
        });
    odf::TextDocument {
        default_style: source.default_style.clone(),
        styles: source.styles.clone(),
        automatic_styles: source.master_styles.clone(),
        data_styles: source.master_data_styles.clone(),
        common_data_styles: source.common_data_styles.clone(),
        list_styles: source.list_styles.clone(),
        automatic_list_styles: source.master_list_styles.clone(),
        page_layout: source.page_layout.clone(),
        pictures: if drawn || !source.master_list_styles.is_empty() {
            source.pictures.clone()
        } else {
            Vec::new()
        },
        gradients: source.gradients.clone(),
        markers: source.markers.clone(),
        stroke_dashes: source.stroke_dashes.clone(),
        fill_images: source.fill_images.clone(),
        // The charts and equations in their lines.
        charts: if drawn {
            source.charts.clone()
        } else {
            Vec::new()
        },
        formulas: if drawn {
            source.formulas.clone()
        } else {
            Vec::new()
        },
        ..odf::TextDocument::default()
    }
}

/// Fills the pages of the sections of the body.
pub(super) fn import_backgrounds(
    source: &Source<'_>,
    document: &mut Document,
    body: &Body,
) -> Result<(), FilterError> {
    // What fills the pages of each section (W098).
    let mut backgrounds = vec![(None, first_master(source))];
    for (id, name) in &body.section_pages {
        if let Some(page) = source.master_page(name) {
            backgrounds.push((Some(*id), page));
        }
    }
    let fills: HashMap<Option<NodeId>, Fill> = backgrounds
        .into_iter()
        .filter_map(|(section, page)| {
            let fill = page
                .background
                .as_ref()
                .and_then(|f| page_fill(source, f))?;
            Some((section, fill))
        })
        .collect();
    // A section without a master page of its own goes on in the one
    // before, with its background.
    let mut shown = fills.get(&None).cloned();
    let mut filled = vec![(None, shown.clone())];
    for paragraph in document.body().iter().skip(1) {
        if let Some(Some(start)) = &paragraph.attrs().start
            && matches!(**start, Start::Section(..))
        {
            let id = paragraph.id();
            if body.section_pages.iter().any(|(s, _)| *s == id) {
                shown = fills.get(&Some(id)).cloned();
            }
            filled.push((Some(id), shown.clone()));
        }
    }
    for (section, fill) in filled {
        if fill.is_some() {
            document.apply(Op::SetSectionBackground { section, fill })?;
        }
    }
    Ok(())
}

/// Fills the pages of the sections that start at paragraphs a deletion took,
/// now in the body (B-076).
pub(super) fn import_taken_backgrounds(
    source: &Source<'_>,
    document: &mut Document,
    body: &Body,
) -> Result<(), FilterError> {
    for (id, name) in &body.taken_masters {
        if let Some(fill) = source
            .master_page(name)
            .and_then(|page| page.background.as_ref())
            .and_then(|f| page_fill(source, f))
            && document.body().iter().any(|p| p.id() == *id)
        {
            document.apply(Op::SetSectionBackground {
                section: Some(*id),
                fill: Some(fill),
            })?;
        }
    }
    Ok(())
}

/// Reads the headers and footers of the sections by `reader`, the reader of
/// the masters, and their tracked changes by `content`, as the regions are
/// in content.xml, with its styles.
pub(super) fn import_margins(
    content: &Reader<'_, '_>,
    reader: &Reader<'_, '_>,
    document: &mut Document,
    masters: Parts<'_, '_>,
    setup: &mut PageSetup,
) -> Result<(), FilterError> {
    // Whether the first section is as other programs make it, before the
    // headers and footers of first and left pages change it.
    let default_section = setup.section == Section::default();
    for &(section, master) in masters {
        for (place, part) in [
            (MarginPages::Default, &master.header, MarginKind::Header),
            (MarginPages::First, &master.header_first, MarginKind::Header),
            (MarginPages::Left, &master.header_left, MarginKind::Header),
            (MarginPages::Default, &master.footer, MarginKind::Footer),
            (MarginPages::First, &master.footer_first, MarginKind::Footer),
            (MarginPages::Left, &master.footer_left, MarginKind::Footer),
        ]
        .into_iter()
        .filter_map(|(pages, part, kind)| Some((MarginPlace::new(kind, pages), part.as_ref()?)))
        // Its three fields (W096).
        .flat_map(|(place, part)| {
            [
                (place, &part.paragraphs),
                (place.with_field(MarginField::Centre), &part.centre),
                (place.with_field(MarginField::Right), &part.right),
            ]
        }) {
            let mut paragraphs = Vec::new();
            let mut restarts = ListRestarts::default();
            // Its comments, put on its text once it is there (W149).
            let mut events = Events::new();
            for paragraph in part {
                paragraphs.push(reader.next(document, paragraph, &mut restarts, &mut events)?);
            }
            // The objects in its lines (EST-12).
            reader.inline_objects(document, part, &mut paragraphs)?;
            // A header that a deletion emptied still has its change.
            if paragraphs.iter().all(Paragraph::is_empty)
                && !events.iter().any(|(_, _, field)| changes::is_mark(field))
            {
                continue;
            }
            // Other programs show the first and left ones whenever they
            // are there; Desk, when the section asks for them.
            if section.is_none() && default_section {
                match place.pages {
                    MarginPages::First => setup.section.first_page_different = true,
                    MarginPages::Left => setup.section.left_right_different = true,
                    MarginPages::Default => {}
                }
            }
            document.apply(Op::SetHeaderFooter {
                section,
                place,
                paragraphs,
            })?;
            content.events(document, events)?;
        }
    }
    Ok(())
}

/// Reads the objects of the masters of the sections (INT-05).
pub(super) fn import_objects(
    reader: &Reader<'_, '_>,
    document: &mut Document,
    masters: Parts<'_, '_>,
    events: &mut Events,
) -> Result<(), FilterError> {
    let setup = *document.page_setup();
    let footer = reader.source.page_layout.footer.as_ref();
    let footer_height = footer
        .and_then(|f| f.min_height)
        .map_or(0.0, |h| length(h).to_pt());
    for &(section, master) in masters {
        // The objects of the paragraphs of the header and the footer,
        // from their tops: the header margin below the top of the paper,
        // and the height of the footer above its margin.
        let frames = |part: &Option<odf::HeaderFooter>| -> Vec<odf::DrawObject> {
            part.iter()
                .flat_map(|p| &p.paragraphs)
                .flat_map(|p| p.frames.iter().cloned())
                .collect()
        };
        let framed = [
            (frames(&master.header), setup.header_margin.to_pt()),
            (
                frames(&master.footer),
                (setup.height - setup.footer_margin).to_pt() - footer_height,
            ),
        ];
        objects::import_master_objects(
            reader.source,
            master,
            section,
            &framed,
            document,
            &mut |document, paragraph, restarts| reader.next(document, paragraph, restarts, events),
        )?;
    }
    Ok(())
}

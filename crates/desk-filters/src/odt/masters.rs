// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The master pages of a text document of ODF: the headers, the footers,
//! the objects and the background of each section.

use std::collections::{HashMap, HashSet};

use desk_model::{
    Document, Fill, MarginField, MarginKind, MarginPages, MarginPlace, NodeId, Op, PageSetup,
    Paragraph, Start,
};
use desk_odf as odf;

use super::body::{Body, SectionMaster, first_master};
use super::changes::{self, Events};
use super::formats::{length, page_fill};
use super::lists::ListRestarts;
use super::objects;
use super::source::Source;
use super::text::Reader;
use crate::FilterError;

impl<'f> SectionMaster<'f> {
    /// The headers and the footers of the section, each with its place.
    fn margins(&self) -> impl Iterator<Item = (MarginPlace, &'f odf::HeaderFooter)> {
        let (page, other) = (self.page, self.other);
        let (_, left) = page.varies();
        [
            (
                MarginKind::Header,
                [&page.header, &page.header_first, &page.header_left],
            ),
            (
                MarginKind::Footer,
                [&page.footer, &page.footer_first, &page.footer_left],
            ),
        ]
        .into_iter()
        .flat_map(move |(kind, [all, of_first, of_left])| {
            // In LibreOffice a header alone may be different in the left
            // pages, which then have the footer of all. First pages have
            // both of their own.
            let of_left = of_left.as_ref();
            let of_left = match all {
                Some(all) if other && left => {
                    Some(of_left.filter(|part| part.display).unwrap_or(all))
                }
                _ => of_left,
            };
            [
                (MarginPages::Default, all.as_ref()),
                (MarginPages::First, of_first.as_ref()),
                (MarginPages::Left, of_left),
            ]
            .into_iter()
            .filter_map(move |(pages, part)| Some((MarginPlace::new(kind, pages), part?)))
        })
    }
}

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
    let own: HashSet<NodeId> = body.section_pages.iter().map(|(id, _)| *id).collect();
    let mut shown = fills.get(&None).cloned();
    let mut filled = vec![(None, shown.clone())];
    for paragraph in document.body().iter().skip(1) {
        if let Some(Some(start)) = &paragraph.attrs().start
            && matches!(**start, Start::Section(..))
        {
            let id = paragraph.id();
            if own.contains(&id) {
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
            && document.body().contains(*id)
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
    masters: &[SectionMaster<'_>],
    setup: &mut PageSetup,
) -> Result<(), FilterError> {
    // Headers are on in Desk when a section shows one.
    for (place, part) in masters.iter().flat_map(SectionMaster::margins) {
        let shown = part.display && !part.paragraphs.is_empty();
        match place.kind {
            MarginKind::Header => setup.headers |= shown,
            MarginKind::Footer => setup.footers |= shown,
        }
    }
    for master in masters {
        let section = master.section;
        // Other programs show those of first and left pages whenever they
        // are there; Desk, when the section asks for them.
        if section.is_none() && master.other {
            let (first, left) = master.page.varies();
            setup.section.first_page_different |= first;
            setup.section.left_right_different |= left;
        }
        for (place, part) in master
            .margins()
            // A hidden one stays hidden when another section shows its own.
            .filter(|(place, part)| {
                let on = match place.kind {
                    MarginKind::Header => setup.headers,
                    MarginKind::Footer => setup.footers,
                };
                part.display || !on
            })
            // Its three fields (W096).
            .flat_map(|(place, part)| {
                [
                    (place, &part.paragraphs),
                    (place.with_field(MarginField::Centre), &part.centre),
                    (place.with_field(MarginField::Right), &part.right),
                ]
            })
        {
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
    masters: &[SectionMaster<'_>],
    events: &mut Events,
) -> Result<(), FilterError> {
    let setup = *document.page_setup();
    let footer = reader.source.page_layout.footer.as_ref();
    let footer_height = footer
        .and_then(|f| f.min_height)
        .map_or(0.0, |h| length(h).to_pt());
    for master in masters {
        // The objects of the paragraphs of the headers and the footers,
        // from their tops: the header margin below the top of the paper,
        // and the height of the footer above its margin.
        let framed: Vec<_> = master
            .margins()
            .map(|(place, part)| {
                let frames = part
                    .paragraphs
                    .iter()
                    .flat_map(|p| p.frames.iter().cloned());
                let top = match place.kind {
                    MarginKind::Header => setup.header_margin.to_pt(),
                    MarginKind::Footer => {
                        (setup.height - setup.footer_margin).to_pt() - footer_height
                    }
                };
                (frames.collect(), top, place.pages)
            })
            .collect();
        objects::import_master_objects(
            reader.source,
            master.page,
            master.section,
            &framed,
            document,
            &mut |document, paragraph, restarts| reader.next(document, paragraph, restarts, events),
        )?;
    }
    Ok(())
}

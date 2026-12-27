// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pages '09 documents to the model, through `desk-iwork`
//! (DOC-22).
//!
//! The module `iwork` converts the text and the objects. Here are the sections,
//! with their headers and footers, the notes and the tables of contents.
//!
//! What the model cannot hold yet, such as headers or list bullets, is
//! left out and recorded in an [`ImportLog`].

use std::collections::HashMap;
use std::sync::Arc;

use desk_iwork::drawables;
use desk_iwork::pages::{NoteProperties, PagesDocument};
use desk_iwork::sf::{Family, Stylesheet, Value};
use desk_iwork::text;
use desk_model::{
    Document, Layout, Length, MarginKind, MarginPages, MarginPlace, Metadata, NodeId, Note,
    NoteFormat, NoteKind, NoteNumbering, NoteSettings, Op, PageSetup, Paragraph, Run, Section,
    SectionStart, Start, StyleId, TextSettings, TocLevel, TocSettings,
};

use crate::FilterError;
use crate::iwork::text::{Importer, columns, paragraph_losses, style_value};
use crate::iwork::{objects, warning};
use crate::log::{Content, Formatting, ImportLog, Warning};

/// Reads a Pages document from the bytes of a flat file or of its index.
pub fn read_pages(bytes: &[u8]) -> Result<Document, FilterError> {
    read_pages_logged(bytes).map(|(document, _)| document)
}

/// Reads a Pages document on disk, a package folder or a flat file.
pub fn read_pages_at(path: &std::path::Path) -> Result<Document, FilterError> {
    read_pages_at_logged(path).map(|(document, _)| document)
}

/// Reads a Pages document from bytes, with what was left out.
pub fn read_pages_logged(bytes: &[u8]) -> Result<(Document, ImportLog), FilterError> {
    import_logged(&desk_iwork::read_pages(bytes)?)
}

/// Reads a Pages document on disk, with what was left out.
pub fn read_pages_at_logged(path: &std::path::Path) -> Result<(Document, ImportLog), FilterError> {
    import_logged(&desk_iwork::read_pages_at(path)?)
}

/// The guides fixed on the pages, each on its own (OBJ-28).
fn fixed_guides(guides: &[drawables::AlignmentGuide]) -> Vec<desk_model::FixedGuide> {
    let mut out: Vec<_> = guides
        .iter()
        .map(|g| desk_model::FixedGuide {
            page: Some(g.page),
            vertical: g.vertical,
            at: Length::from_pt(g.offset),
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A layout of Pages: its columns and margins (EST-07, EST-10).
fn layout(sheet: &Stylesheet, style: Option<&str>) -> Layout {
    let mut out = Layout::default();
    let Some(style) = style else { return out };
    let get = |name| style_value(sheet, style, Family::Layout, name);
    if let Some(value) = get("columns") {
        out.columns = columns(value);
    }
    if let Some(Value::Padding {
        top,
        left,
        bottom,
        right,
    }) = get("layoutMargins")
    {
        let length = |v: f64| Length::from_pt(v.max(0.0));
        out.before = length(*top);
        out.after = length(*bottom);
        out.left = length(*left);
        out.right = length(*right);
    }
    // A layout that is not continuous starts on a new page.
    if let Some(Value::Number(n)) = get("layoutContinuous") {
        out.new_page = *n == 0.0;
    }
    out
}

/// A section of Pages: how it starts and numbers its pages (EST-16,
/// EST-18, EST-19).
fn section(sheet: &Stylesheet, style: Option<&str>) -> Section {
    let mut out = Section::default();
    let Some(style) = style else { return out };
    let number = |name| match style_value(sheet, style, Family::Section, name) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    };
    // Kind 1 starts the numbers again at the start number; 0 counts on.
    if number("sectionPageNumberKind") == Some(1.0) {
        out.first_number = Some(number("sectionPageNumberStart").unwrap_or(1.0).max(0.0) as u32);
    }
    out.first_page_different = number("pageMasterFirstPageDifferent").is_some_and(|n| n != 0.0);
    out.left_right_different =
        number("pageMasterLeftRightPagesDifferent").is_some_and(|n| n != 0.0);
    // Hide on First Page of Section, as Pages 15.4 saves it (B-097).
    out.hide_first = number("pageMasterHideFirst").is_some_and(|n| n != 0.0);
    // Pages saves 1 for a right page (est-12-16-section-headers).
    out.start = match number("startKind") {
        Some(1.0) => SectionStart::RightPage,
        Some(2.0) => SectionStart::LeftPage,
        _ => SectionStart::AnyPage,
    };
    // "Use previous headers and footers", on unless the section says.
    out.own_margins = number("inheritPreviousHF") == Some(0.0);
    out
}

/// What tables of contents list, from the paragraph styles of Pages
/// (EST-22, EST-23): those shown in them (`showInTOC`), each with the
/// style of its entries (`tocStyle`), which shows page numbers unless it
/// says not to (`SLTOCShowPageNumber`).
fn toc_settings(
    sheet: &Stylesheet,
    ids: &HashMap<(Family, String), StyleId>,
    page_links: bool,
) -> TocSettings {
    let mut levels: Vec<TocLevel> = Vec::new();
    for style in sheet
        .styles
        .iter()
        .filter(|s| s.family == Family::Paragraph)
    {
        let Some(ident) = &style.ident else { continue };
        let Some(&id) = ids.get(&(Family::Paragraph, ident.clone())) else {
            continue;
        };
        let chain = sheet.ancestry(style);
        let get = |name: &str| chain.iter().find_map(|s| s.properties.get(name));
        let shown = matches!(get("showInTOC"), Some(Value::Number(n)) if *n != 0.0);
        let Some(Value::StyleRef(entry)) = get("tocStyle") else {
            continue;
        };
        if !shown || levels.iter().any(|l| l.style == id) {
            continue;
        }
        let Some(entry_style) = sheet.find(entry) else {
            continue;
        };
        // Choosing the style of the entries in the TOC Inspector points to
        // a style of its own over the named one (est-22-toc-page-links).
        let Some(&entry_id) = sheet
            .ancestry(entry_style)
            .iter()
            .find_map(|s| ids.get(&(Family::Paragraph, s.ident.clone()?)))
        else {
            continue;
        };
        let page_number = !matches!(
            sheet
                .ancestry(entry_style)
                .iter()
                .find_map(|s| s.properties.get("SLTOCShowPageNumber")),
            Some(Value::Number(n)) if *n == 0.0
        );
        levels.push(TocLevel {
            style: id,
            entry: entry_id,
            page_number,
        });
    }
    // In the order of the levels of their entries, by name.
    let name = |id: StyleId| -> String {
        sheet
            .styles
            .iter()
            .find(|s| ids.get(&(s.family, s.ident.clone().unwrap_or_default())) == Some(&id))
            .and_then(|s| s.name.clone())
            .unwrap_or_default()
    };
    levels.sort_by_key(|l| name(l.entry));
    TocSettings { levels, page_links }
}

/// How the notes of a document show, from those of Pages (EST-13,
/// EST-15).
fn note_settings(properties: NoteProperties) -> NoteSettings {
    let defaults = NoteSettings::default();
    NoteSettings {
        kind: match properties.kind {
            1 => NoteKind::DocumentEndnotes,
            2 => NoteKind::SectionEndnotes,
            _ => NoteKind::Footnotes,
        },
        format: match properties.format {
            1 => NoteFormat::Roman,
            2 => NoteFormat::Symbols,
            _ => NoteFormat::Arabic,
        },
        numbering: match properties.numbering {
            1 => NoteNumbering::Page,
            2 => NoteNumbering::Section,
            _ => NoteNumbering::Continuous,
        },
        gap: properties
            .gap
            .map_or(defaults.gap, |g| Length::from_pt(g.max(0.0))),
    }
}

/// The header or footer of the model that a header or footer of Pages is,
/// by its name.
///
/// Pages names those of the first section as `SFWPDefaultOddHeaderIdentifier`
/// and those of a later section after its style, as
/// `section-style-16-first-page-footer`.
fn margin_place(kind: MarginKind, name: &str) -> Option<MarginPlace> {
    let name = name.to_ascii_lowercase();
    let pages = if name.contains("odd") {
        MarginPages::Default
    } else if name.contains("first") {
        MarginPages::First
    } else if name.contains("even") {
        MarginPages::Left
    } else {
        return None;
    };
    Some(MarginPlace::new(kind, pages))
}

/// Maps a Pages document to the model.
pub fn import(source: &PagesDocument) -> Result<Document, FilterError> {
    import_logged(source).map(|(document, _)| document)
}

/// Maps a Pages document to the model, with what was left out.
pub fn import_logged(source: &PagesDocument) -> Result<(Document, ImportLog), FilterError> {
    let mut log = ImportLog::default();
    for (element, count) in &source.skipped {
        log.add(warning(element), *count);
    }
    // Image bullets are kept when their pictures can be read.
    let pictures: Vec<(String, desk_model::Picture)> = source
        .files
        .iter()
        .filter_map(|(path, bytes)| {
            Some((path.clone(), crate::picture::picture(Arc::clone(bytes))?))
        })
        .collect();
    // Pictures placed as objects keep their detail, up to the size the
    // ODT import allows; they were scaled down to the size of a bullet.
    let by_path: HashMap<&str, &desk_model::Picture> = pictures
        .iter()
        .map(|(p, picture)| (p.as_str(), picture))
        .collect();
    let object_pictures: Vec<(String, desk_model::Picture)> = source
        .files
        .iter()
        .filter_map(|(path, bytes)| {
            // Only a converted picture comes out otherwise than for a
            // bullet; the others are not read twice.
            let picture = if crate::picture::scaled_when_read(bytes) {
                crate::picture::picture_within(Arc::clone(bytes), crate::picture::OBJECT_MAX_SIDE)?
            } else {
                (*by_path.get(path.as_str())?).clone()
            };
            Some((path.clone(), picture))
        })
        .collect();
    let images_kept = source
        .file_paths()
        .iter()
        .all(|path| pictures.iter().any(|(p, _)| p == path));
    // Each paragraph counts once for each kind of formatting it loses.
    for paragraph in &source.body {
        for formatting in paragraph_losses(&source.stylesheet, paragraph) {
            if formatting == Formatting::ImageBullets && images_kept {
                continue;
            }
            log.add(Warning::Formatting(formatting), 1);
        }
    }

    let mut importer = Importer::new(&source.stylesheet, &pictures, &object_pictures)?;
    importer.notes = source
        .notes
        .iter()
        .map(|_| importer.document.new_id())
        .collect();
    let first = importer
        .document
        .body()
        .get(0)
        .expect("a new document has a paragraph")
        .id();
    // The first section and layout are those of the page setup; each
    // later one starts at its first paragraph.
    let sheet = &source.stylesheet;
    let first_section = source
        .body
        .first()
        .map_or_else(Section::default, |p| section(sheet, p.section.as_deref()));
    let first_layout = source
        .body
        .first()
        .map_or_else(Layout::default, |p| layout(sheet, p.layout.as_deref()));
    // The ids of the paragraphs that entries of tables of contents name,
    // ahead of them.
    let mut ahead: HashMap<usize, NodeId> = HashMap::new();
    for (i, paragraph) in source.body.iter().enumerate() {
        for mark in &paragraph.marks {
            let id = *ahead.entry(i).or_insert_with(|| importer.document.new_id());
            importer.marks.entry(mark.clone()).or_insert(id);
        }
    }
    let mut index = 1;
    // The sections after the first with headers and footers of their
    // own, by their style, with the paragraph that starts each.
    let mut own_sections: HashMap<&str, NodeId> = HashMap::new();
    // A page break that ends a paragraph ends it, as a return does: Pages
    // lays out no empty rest after it, and the next paragraph starts the
    // new page (EST-04).
    let mut break_before_next = false;
    for (i, paragraph) in source.body.iter().enumerate() {
        // Pages '09 ends a table of contents with an empty paragraph,
        // which Pages 15.4 takes into the table when it opens the
        // document: no empty line shows after it (B-022).
        let ends_toc = i > 0
            && source.body[i - 1].toc
            && !paragraph.toc
            && paragraph.section.is_none()
            && paragraph.layout.is_none()
            && !paragraph.column_break_before
            && paragraph.marks.is_empty()
            && paragraph
                .runs
                .iter()
                .all(|r| r.text.is_empty() && r.field.is_none() && r.bookmark.is_none());
        if ends_toc {
            continue;
        }
        importer.next_id = ahead.get(&i).copied();
        let start = match (&paragraph.section, &paragraph.layout) {
            _ if i == 0 => None,
            (Some(s), l) => Some(Start::Section(
                section(sheet, Some(s)),
                layout(sheet, l.as_deref()),
            )),
            (None, Some(l)) => Some(Start::Layout(layout(sheet, Some(l)))),
            (None, None) => None,
        };
        let own = match (&start, &paragraph.section) {
            (Some(Start::Section(s, _)), Some(style)) if s.own_margins => Some(style.as_str()),
            _ => None,
        };
        importer.in_body = true;
        let built = importer.paragraph(paragraph, start.map(std::sync::Arc::new));
        importer.in_body = false;
        let mut built = built?;
        if std::mem::take(&mut break_before_next)
            && let Some(first) = built.first_mut()
        {
            let mut attrs = first.attrs().clone();
            attrs.page_break_before = Some(true);
            let runs: Vec<Run> = first.runs().cloned().collect();
            *first = Paragraph::from_runs(first.id(), first.style(), attrs, runs)?;
        }
        let next_starts = source
            .body
            .get(i + 1)
            .is_some_and(|n| n.section.is_none() && n.layout.is_none());
        if built.len() > 1 && next_starts && built.last().is_some_and(Paragraph::is_empty) {
            built.pop();
            break_before_next = true;
        }
        if let (Some(style), Some(first)) = (own, built.first()) {
            own_sections.insert(style, first.id());
        }
        for built in built {
            importer.document.apply(Op::InsertParagraph {
                index,
                paragraph: built,
            })?;
            index += 1;
        }
    }
    // The headers and footers, with the styles of the body.
    let first_style = source.body.first().and_then(|p| p.section.as_deref());
    // Those named after the style of the first section are its own, over
    // the default ones, as Pages shows them.
    let of_first = |name: &str| first_style.is_some_and(|s| name.starts_with(&format!("{s}-")));
    for (kind, parts) in [
        (MarginKind::Header, &source.headers),
        (MarginKind::Footer, &source.footers),
    ] {
        for (name, paragraphs) in parts {
            let Some(place) = margin_place(kind, name) else {
                continue;
            };
            // Those of a later section are named after its style; those of
            // a section that uses the headers before it are not shown.
            let section = if of_first(name) {
                None
            } else if name.starts_with("SFWPDefault") {
                let named = parts
                    .iter()
                    .any(|(n, _)| of_first(n) && margin_place(kind, n) == Some(place));
                if named {
                    continue;
                }
                None
            } else {
                match own_sections
                    .iter()
                    .find(|(style, _)| name.starts_with(&format!("{style}-")))
                {
                    Some((_, id)) => Some(*id),
                    None => continue,
                }
            };
            let mut built = Vec::new();
            importer.in_margin = true;
            for paragraph in paragraphs {
                built.extend(importer.paragraph(paragraph, None)?);
            }
            importer.in_margin = false;
            if built.iter().all(Paragraph::is_empty) {
                built.clear();
            }
            importer.document.apply(Op::SetHeaderFooter {
                section,
                place,
                paragraphs: built,
            })?;
        }
    }
    // The notes, with the styles of the body, and the marks of their own
    // that the body gives them.
    let marks: Vec<Option<&str>> = source
        .body
        .iter()
        .flat_map(|p| &p.runs)
        .filter_map(|r| match &r.field {
            Some(text::Field::Note { mark }) => Some(mark.as_deref()),
            _ => None,
        })
        .collect();
    for (i, paragraphs) in source.notes.iter().enumerate() {
        let id = importer.notes[i];
        importer.note = Some(id);
        let mut built = Vec::new();
        for paragraph in paragraphs {
            built.extend(importer.paragraph(paragraph, None)?);
        }
        importer.note = None;
        if built.is_empty() {
            built.push(Paragraph::new(importer.document.new_id(), importer.body));
        }
        importer.document.apply(Op::SetNote {
            id,
            note: Some(Note {
                id,
                mark: marks.get(i).copied().flatten().map(Into::into),
                paragraphs: built.into(),
            }),
        })?;
    }
    // The floating objects, on their pages and on the masters of their
    // sections.
    let (floating, inline) =
        objects::import_objects(&mut importer, source, first_style, &own_sections)?;
    log.add(Warning::Content(Content::FloatingObjects), floating);
    log.add(Warning::Content(Content::InlineObjects), inline);
    // The comments on the text of the body; those on objects are on them
    // already. Pages '09 keeps no author, date or replies for them; one
    // without its text is a highlight. Those on headers, footers, notes,
    // the text of objects and cells are left out.
    let mut on_body: Vec<(&String, NodeId)> =
        importer.comments.iter().map(|(f, i)| (f, *i)).collect();
    on_body.sort_by_key(|(_, id)| *id);
    for (field, id) in on_body {
        let text = source
            .annotations
            .iter()
            .find(|a| &a.target == field)
            .map_or("", |a| a.text.as_str());
        importer.document.apply(Op::SetComment {
            id,
            comment: Some(desk_model::Comment {
                id,
                author: "".into(),
                date: None,
                text: text.into(),
                replies: std::sync::Arc::new([]),
                surface: None,
            }),
        })?;
    }
    let elsewhere = source
        .annotations
        .iter()
        .filter(|a| {
            !importer.comments.contains_key(&a.target)
                && !importer.comments_on_objects.contains(&a.target)
        })
        .count()
        .max(importer.comments_elsewhere.len());
    log.add(Warning::Content(Content::Comments), elsewhere);
    let toc_ids = importer.ids.clone();
    let mut document = importer.document;
    if index > 1 {
        document.apply(Op::RemoveParagraph { paragraph: first })?;
    }

    let page = source.page;
    let length = |v: f64| Length::from_pt(v);
    document.apply(Op::SetPageSetup {
        page: PageSetup {
            width: length(page.width),
            height: length(page.height),
            margin_top: length(page.top),
            margin_bottom: length(page.bottom),
            margin_left: length(page.left),
            margin_right: length(page.right),
            facing_pages: page.facing,
            section: first_section,
            layout: first_layout,
            headers: source.has_headers,
            footers: source.has_footers,
            header_margin: length(page.header),
            footer_margin: length(page.footer),
            // A document without body text is laid out page by page
            // (INT-03).
            layout_pages: (!source.has_body).then_some(source.pages.max(1)),
            // Where Pages '09 keeps vertical text is not known; the
            // current Pages keeps it in the document (W071).
            vertical: source.vertical,
        },
    })?;
    // Whether Pages hyphenates and forms ligatures at all, from the
    // Document Inspector (TXT-09, FMT-09).
    document.apply(Op::SetTextSettings {
        settings: TextSettings {
            hyphenation: source.auto_hyphenation,
            ligatures: source.use_ligatures,
            notes: note_settings(source.note_properties),
            toc: toc_settings(&source.stylesheet, &toc_ids, source.toc_links),
            guides: fixed_guides(&source.guides),
            ..TextSettings::default()
        },
    })?;
    // A document saved in outline view opens in it, and prints as it
    // (TXT-14, DOC-16).
    let outliner = source.outliner;
    if outliner.shown {
        document.set_view(Some(desk_model::ViewSettings {
            zoom: desk_model::ViewZoom::Percent(100),
            two_pages: false,
            outline: true,
            outline_options: desk_model::OutlineOptions {
                levels: outliner
                    .filter_level
                    .and_then(|l| u8::try_from(l + 1).ok())
                    .filter(|l| *l <= desk_model::MAX_OUTLINE_LEVEL),
                first_line: outliner.lines.is_some(),
                thumbnails: outliner.thumbnails,
            },
            markup: desk_model::Markup::Markup,
        }));
    }
    let meta = &source.metadata;
    document.apply(Op::SetMetadata {
        metadata: Metadata {
            title: meta.title.clone(),
            author: meta.authors.join(", "),
            comments: meta.comment.clone(),
            keywords: meta.keywords.clone(),
        },
    })?;
    Ok((document, log))
}

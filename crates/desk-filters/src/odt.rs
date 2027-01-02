// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! OpenDocument text (ODT) to and from the document model.
//!
//! Common ODF styles become model styles. Automatic styles, which ODF uses
//! for formatting set directly on paragraphs and text, become attributes
//! on the paragraphs and runs, and are made again when writing. The
//! default paragraph style of the model is written as the ODF style named
//! `Standard`, which is what other programs use for it.

use desk_model::{Document, Op};
use desk_odf as odf;

use crate::FilterError;
use crate::log::{Content, FileProblem, ImportLog, Warning};
use body::MASTERS_LEFT_OUT;
use captures::import_captures;
pub use export::export;
pub(crate) use formats::{TextFills, odf_outline};
use import::import_text;
pub(crate) use objects::{chart_picture, parametric_shape};
pub(crate) use source::odf_locale;

mod automatic;
mod body;
mod captures;
mod changes;
mod chart_import;
mod chart_looks;
mod comments;
pub(crate) mod data_styles;
mod export;
pub(crate) mod fields;
mod formats;
mod import;
mod links;
mod lists;
mod masters;
mod notes;
mod objects;
mod rules;
mod sheets;
mod slides;
mod source;
mod stories;
mod styles;
mod tables;
mod text;
mod tracked;

/// Reads an ODT file into a document.
pub fn read_odt(bytes: &[u8]) -> Result<Document, FilterError> {
    import(&odf::read_odt(bytes)?)
}

/// Reads an ODT file into a document, with what was left out (INT-22).
pub fn read_odt_logged(bytes: &[u8]) -> Result<(Document, ImportLog), FilterError> {
    logged(&odf::read_odt(bytes)?, import)
}

/// Reads an ODP file into a presentation, with what was left out (SF-13).
pub fn read_odp_logged(bytes: &[u8]) -> Result<(Document, ImportLog), FilterError> {
    logged(&odf::read_odp_document(bytes)?, import_presentation)
}

/// Imports the streams read with `import`, and logs what was left out.
fn logged(
    source: &odf::TextDocument,
    import: impl FnOnce(&odf::TextDocument) -> Result<Document, FilterError>,
) -> Result<(Document, ImportLog), FilterError> {
    let mut log = ImportLog::default();
    for (element, count) in &source.skipped {
        let content = match element.as_str() {
            // The tables left out of a spreadsheet are its sheets.
            "table" if source.sheets.is_some() => Content::Sheets,
            "table-row" => Content::Rows,
            "page" if source.slides.is_some() => Content::Slides,
            "table" => Content::Tables,
            "annotation" => Content::Comments,
            "changed-region" => Content::AcceptedChanges,
            "object" => Content::UnreadObjects,
            "capture" => Content::Captures,
            other => Content::Other(other.to_owned()),
        };
        log.add(Warning::Content(content), *count);
    }
    let read = crate::picture::ReadOnce::new();
    MASTERS_LEFT_OUT.set(0);
    let document = import(source)?;
    log_files(source, &read, &mut log);
    let masters = Content::Other("master-page".to_owned());
    log.add(Warning::Content(masters), MASTERS_LEFT_OUT.get());
    let captured = document.captured_pages().len();
    let lost = source.captures.len().saturating_sub(captured);
    log.add(Warning::Content(Content::Captures), lost);
    // Changes whose marks no text that Desk reads has, as in tables, are
    // left out as accepted.
    // The pieces of one change are regions of their own (B-073).
    let regions = source
        .tracked_changes
        .iter()
        .map(changes::key)
        .collect::<std::collections::HashSet<_>>()
        .len();
    let unread = regions.saturating_sub(document.changes().iter().count());
    if unread > 0 {
        log.add(Warning::Content(Content::AcceptedChanges), unread);
    }
    Ok((document, log))
}

/// The most files that the log names one by one: the others of a hostile
/// file are counted.
const MAX_NAMED: usize = 100;

/// Logs each picture, movie and sound that the document shows and Desk
/// could not open, with the reason (B-194).
fn log_files(source: &odf::TextDocument, read: &crate::picture::ReadOnce, log: &mut ImportLog) {
    let files: std::collections::HashMap<&str, &[u8]> = source
        .pictures
        .iter()
        .map(|(path, bytes)| (path.as_str(), &**bytes))
        .collect();
    let unread = read.unread().into_iter().map(|path| {
        let known = files
            .get(path.as_str())
            .is_some_and(|bytes| crate::picture::is_known(bytes));
        let problem = if known {
            FileProblem::Damaged
        } else {
            FileProblem::Format
        };
        (path, problem)
    });
    let shown = read.shown();
    // One the package does not have loses nothing when another picture of
    // its frame shows in its place.
    let lost = |href: &str, why| why != odf::Unread::Missing || !shown.contains(href);
    let absent = source.unread.iter().filter(|(href, why)| lost(href, *why));
    let absent = absent.map(|(href, why)| {
        let problem = match why {
            odf::Unread::Missing => FileProblem::Missing,
            odf::Unread::TooLarge => FileProblem::Damaged,
            odf::Unread::Outside => FileProblem::Outside,
        };
        (href.clone(), problem)
    });
    for (at, (path, problem)) in unread.chain(absent).enumerate() {
        let name = path.strip_prefix("./").unwrap_or(&path);
        // A link without a name is a picture written in the text itself.
        let content = if at < MAX_NAMED && !name.is_empty() {
            Content::File(name.chars().take(MAX_NAME).collect(), problem)
        } else {
            Content::MoreFiles
        };
        log.add(Warning::Content(content), 1);
    }
}

/// The most characters of the name of a file in the log.
const MAX_NAME: usize = 200;

/// Writes a document as an ODT file.
pub fn write_odt(document: &Document) -> Result<Vec<u8>, FilterError> {
    let _work = desk_table::share_work();
    Ok(odf::write_odt(&export(document))?)
}

/// Writes a document as ODT with a preview of its first page, a PNG image
/// (DOC-09).
pub fn write_odt_with_thumbnail(
    document: &Document,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, FilterError> {
    // The formulas of all the tables of the document share one budget.
    let _work = desk_table::share_work();
    Ok(odf::write_odt_with_thumbnail(&export(document), thumbnail)?)
}

/// Reads an ODS file into a spreadsheet (SF-13). The cells that a sheet
/// of another program uses become a table called `table` and a number;
/// a sheet without a name is called `sheet` and a number.
pub fn read_ods(bytes: &[u8], sheet: &str, table: &str) -> Result<Document, FilterError> {
    import_spreadsheet(&odf::read_ods_document(bytes)?, sheet, table)
}

/// Reads an ODS file into a spreadsheet, as [`read_ods`], with what was
/// left out: the sheets past the most read, the rows past those a table
/// reads, and the cells with content that no table took (INT-22).
pub fn read_ods_logged(
    bytes: &[u8],
    sheet: &str,
    table: &str,
) -> Result<(Document, ImportLog), FilterError> {
    let mut cells = 0;
    let (document, mut log) = logged(&odf::read_ods_document(bytes)?, |source| {
        let (document, left_out) = spreadsheet(source, sheet, table)?;
        cells = left_out;
        Ok(document)
    })?;
    log.add(Warning::Content(Content::Cells), cells);
    Ok((document, log))
}

/// Makes a spreadsheet of what an ODS file holds: its styles and objects
/// as in ODT, and its sheets.
pub fn import_spreadsheet(
    source: &odf::TextDocument,
    sheet: &str,
    table: &str,
) -> Result<Document, FilterError> {
    Ok(spreadsheet(source, sheet, table)?.0)
}

/// [`import_spreadsheet`], with the number of cells with content that no
/// table took.
fn spreadsheet(
    source: &odf::TextDocument,
    sheet: &str,
    table: &str,
) -> Result<(Document, usize), FilterError> {
    let _read_once = crate::picture::ReadOnce::new();
    let names: Vec<String> = source
        .sheets
        .iter()
        .flatten()
        .map(|s| s.grid.name.clone().unwrap_or_default())
        .collect();
    let (pages, cells, charts) = sheets::on_pages(source, table);
    let mut document = import_text(&pages, charts)?.into_spreadsheet(&names, sheet);
    let sheets = source.sheets.iter().flatten();
    comments::import_on_surfaces(&mut document, sheets.map(|s| &s.annotations[..]))?;
    let names: Vec<Option<&str>> = names.iter().map(|name| Some(name.as_str())).collect();
    links::numbered(&mut document, &names)?;
    Ok((document, cells))
}

/// Reads an ODP file into a presentation (SF-13).
pub fn read_odp(bytes: &[u8]) -> Result<Document, FilterError> {
    import_presentation(&odf::read_odp_document(bytes)?)
}

/// Makes a presentation of what an ODP file holds: its styles and objects
/// as in ODT, and its slides, each a page of a page layout document.
pub fn import_presentation(source: &odf::TextDocument) -> Result<Document, FilterError> {
    let slides = slides::slides_of(source);
    let mut document = import(&slides::as_pages(source))?.into_presentation(&slides);
    let slides = source.slides.iter().flatten();
    comments::import_on_surfaces(&mut document, slides.map(|s| &s.annotations[..]))?;
    let slides = source.slides.iter().flatten();
    let names: Vec<Option<&str>> = slides.map(|s| s.name.as_deref()).collect();
    links::numbered(&mut document, &names)?;
    Ok(document)
}

/// Writes a presentation as ODP with a preview of its first slide, a PNG
/// image (SF-13).
pub fn write_odp_with_thumbnail(
    document: &Document,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, FilterError> {
    let _work = desk_table::share_work();
    Ok(odf::write_odp_with_thumbnail(&export(document), thumbnail)?)
}

/// Writes a presentation as an ODP template (`.otp`), as
/// [`write_odp_with_thumbnail`] writes a presentation (SF-14).
pub fn write_otp_with_thumbnail(
    document: &Document,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, FilterError> {
    let _work = desk_table::share_work();
    Ok(odf::write_otp_with_thumbnail(&export(document), thumbnail)?)
}

/// Writes a spreadsheet as ODS with a preview of its first sheet, a PNG
/// image (SF-13).
pub fn write_ods_with_thumbnail(
    document: &Document,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, FilterError> {
    let _work = desk_table::share_work();
    Ok(odf::write_ods_with_thumbnail(&export(document), thumbnail)?)
}

/// Writes a spreadsheet as an ODS template (`.ots`), as
/// [`write_ods_with_thumbnail`] writes a spreadsheet (SF-14).
pub fn write_ots_with_thumbnail(
    document: &Document,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, FilterError> {
    let _work = desk_table::share_work();
    Ok(odf::write_ots_with_thumbnail(&export(document), thumbnail)?)
}

/// Writes a document as an ODT template (`.ott`) with a preview of its
/// first page, which opens as a new document (DOC-13).
pub fn write_ott_with_thumbnail(
    document: &Document,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, FilterError> {
    let _work = desk_table::share_work();
    Ok(odf::write_ott_with_thumbnail(&export(document), thumbnail)?)
}

/// Builds a document from an ODF text document.
pub fn import(source: &odf::TextDocument) -> Result<Document, FilterError> {
    let _read_once = crate::picture::ReadOnce::new();
    // A page layout document has no body: the empty paragraphs that give
    // other programs its pages are left out (INT-03).
    if let Some(pages) = source.text_settings.layout_pages {
        let mut source = source.clone();
        source.body.truncate(1);
        if let Some(first) = source.body.first_mut() {
            first.spans.clear();
            first.frames.clear();
        }
        let mut document = import_text(&source, sheets::ChartSheets::default())?;
        changes::prune(&mut document)?;
        let mut setup = *document.page_setup();
        setup.layout_pages = Some(pages);
        document.apply(Op::SetPageSetup { page: setup })?;
        return import_captures(&source, document);
    }
    let mut document = import_text(source, sheets::ChartSheets::default())?;
    changes::prune(&mut document)?;
    import_captures(source, document)
}

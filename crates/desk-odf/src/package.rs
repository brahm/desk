// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The zip package of a text document.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Read, Write};

use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::OdfError;
use crate::read::read_streams;
use crate::text::{TextDocument, Unread};
use crate::write::{VERSION, write_streams};

/// The media type of a text document.
pub const MEDIA_TYPE: &str = "application/vnd.oasis.opendocument.text";

/// The media type of a text template (`.ott`), which opens as a new
/// document (DOC-13).
pub const TEMPLATE_MEDIA_TYPE: &str = "application/vnd.oasis.opendocument.text-template";

/// The largest XML stream read, uncompressed, so that a small hostile
/// file cannot take all the memory.
pub const MAX_STREAM: u64 = 64 << 20;

/// The most bytes that the pictures and the other files of a package of
/// this size may take together, uncompressed, so that a small hostile
/// file cannot take all the memory.
///
/// Those of a person are compressed already, and grow little: a large
/// package may hold as much as four times its size.
pub fn most_files(package: usize) -> u64 {
    (512 << 20).max(4 * package as u64)
}

/// The bytes of a file of a package; `None` when it is larger than
/// [`MAX_STREAM`] or than what is `left`, from which it takes its size.
fn file_within(file: impl Read, left: &mut u64) -> std::io::Result<Option<Vec<u8>>> {
    let most = MAX_STREAM.min(*left);
    let mut bytes = Vec::new();
    file.take(most + 1).read_to_end(&mut bytes)?;
    let read = bytes.len() as u64;
    *left = left.saturating_sub(read);
    Ok((read <= most).then_some(bytes))
}

fn stream(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &'static str,
) -> Result<Option<String>, OdfError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_STREAM + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_STREAM {
        return Err(OdfError::TooLarge(name));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| OdfError::Malformed(format!("{name} is not UTF-8")))
}

/// Reads a text document (ODT) from the bytes of its package.
///
/// A package encrypted with a password gives [`OdfError::Encrypted`]:
/// [`crate::decrypt_package`] opens it with the password first.
pub fn read_odt(bytes: &[u8]) -> Result<TextDocument, OdfError> {
    read_odt_within(bytes, &mut most_files(bytes.len()))
}

/// Reads a text document as [`read_odt`], whose files take at most the
/// bytes `left`, and take them from it: those of several documents share
/// one amount.
pub fn read_odt_within(bytes: &[u8], left: &mut u64) -> Result<TextDocument, OdfError> {
    let document = read_package(bytes, [MEDIA_TYPE, TEMPLATE_MEDIA_TYPE], left)?;
    if document.sheets.is_some() {
        return Err(OdfError::WrongType(crate::SPREADSHEET_TYPE.to_owned()));
    }
    if document.slides.is_some() {
        return Err(OdfError::WrongType(crate::PRESENTATION_TYPE.to_owned()));
    }
    Ok(document)
}

/// Reads a spreadsheet (ODS) whole from the bytes of its package, as
/// [`read_odt`] reads a text document (SF-13).
pub fn read_ods_document(bytes: &[u8]) -> Result<TextDocument, OdfError> {
    let document = read_package(
        bytes,
        [crate::SPREADSHEET_TYPE, SPREADSHEET_TEMPLATE_TYPE],
        &mut most_files(bytes.len()),
    )?;
    if document.sheets.is_none() || document.slides.is_some() {
        return Err(OdfError::Missing("office:spreadsheet"));
    }
    Ok(document)
}

/// Reads a presentation (ODP) whole from the bytes of its package, as
/// [`read_odt`] reads a text document (SF-13).
pub fn read_odp_document(bytes: &[u8]) -> Result<TextDocument, OdfError> {
    let document = read_package(
        bytes,
        [crate::PRESENTATION_TYPE, crate::PRESENTATION_TEMPLATE_TYPE],
        &mut most_files(bytes.len()),
    )?;
    if document.slides.is_none() {
        return Err(OdfError::Missing("office:presentation"));
    }
    Ok(document)
}

/// Writes a presentation (ODP), whose body is its `slides`, with a
/// preview of its first slide (SF-13).
pub fn write_odp_with_thumbnail(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, OdfError> {
    write_package(document, thumbnail, crate::PRESENTATION_TYPE)
}

/// Writes a presentation template (OTP), as [`write_odp_with_thumbnail`]
/// writes a presentation (SF-14).
pub fn write_otp_with_thumbnail(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, OdfError> {
    write_package(document, thumbnail, crate::PRESENTATION_TEMPLATE_TYPE)
}

/// The media type of a spreadsheet template (`.ots`).
pub const SPREADSHEET_TEMPLATE_TYPE: &str =
    "application/vnd.oasis.opendocument.spreadsheet-template";

/// Reads a document whose `mimetype`, when it has one, is one of
/// `media_types`: a document and its template, which reads as a
/// document. Its files take the bytes `left` ([`most_files`]).
fn read_package(
    bytes: &[u8],
    media_types: [&str; 2],
    left: &mut u64,
) -> Result<TextDocument, OdfError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    if crate::crypt::is_encrypted(bytes) {
        return Err(OdfError::Encrypted);
    }
    if let Some(media_type) = stream(&mut archive, "mimetype")? {
        let media_type = media_type.trim();
        if !media_types.contains(&media_type) {
            return Err(OdfError::WrongType(media_type.to_owned()));
        }
    }
    let content = stream(&mut archive, "content.xml")?.ok_or(OdfError::Missing("content.xml"))?;
    let styles = stream(&mut archive, "styles.xml")?;
    let meta = stream(&mut archive, "meta.xml")?;
    let settings = stream(&mut archive, "settings.xml")?;
    let mut document = read_streams(&content, styles.as_deref(), meta.as_deref())?;
    document.tabs_relative_to_indent = settings
        .as_deref()
        .and_then(crate::read::tabs_relative_to_indent);
    document.load_readonly = settings
        .as_deref()
        .and_then(|s| crate::read::config_bool(s, "LoadReadonly"));
    document.style_shortcuts = settings
        .as_deref()
        .map(crate::read::style_shortcuts)
        .unwrap_or_default();
    document.text_settings = settings
        .as_deref()
        .map(crate::read::text_settings)
        .unwrap_or_default();
    document.view = settings
        .as_deref()
        .map(crate::read::view_settings)
        .unwrap_or_default();
    // The pictures that the lists link to inside the package.
    let mut hrefs: BTreeSet<String> = document
        .list_styles
        .iter()
        .chain(&document.automatic_list_styles)
        .chain(&document.master_list_styles)
        .flat_map(|s| &s.levels)
        .filter_map(|l| match &l.label {
            crate::text::ListLabel::Image { href, .. } => Some(href.clone()),
            _ => None,
        })
        .chain(
            objects(&document)
                .flat_map(|o| o.hrefs())
                .map(str::to_owned),
        )
        .chain(document.fill_images.iter().map(|i| i.href.clone()))
        .chain(
            // The pictures that fill the cells of tables.
            (document.automatic_styles.iter().chain(&document.styles))
                .filter_map(|s| s.properties.table.background_image.as_ref())
                .map(|image| image.href.clone()),
        )
        .collect();
    // Where each file is, by its name: the zip walks over all of them to
    // find that it has no file of a name (S-028).
    let places: HashMap<String, usize> = archive
        .file_names()
        .enumerate()
        .filter_map(|(place, name)| Some((name.ok()?.into_owned(), place)))
        .collect();
    let place = |archive: &ZipArchive<_>, name: &str| {
        archive
            .index_for_name_raw(name.as_bytes())
            .or_else(|| places.get(name).copied())
    };
    let mut unread = Vec::new();
    while let Some(href) = hrefs.pop_first() {
        if href.contains("://") || href.starts_with('/') {
            unread.push((href, Unread::Outside));
            continue;
        }
        let path = href.strip_prefix("./").unwrap_or(&href);
        let folder = path.trim_end_matches('/');
        let mut stream = |name: &str, left: &mut u64| {
            let at = place(&archive, &format!("{folder}/{name}"));
            let file = at.and_then(|at| archive.by_index(at).ok());
            file.map(|file| file_within(file, left)).transpose()
        };
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).ok();
        if let Some(content) = stream("content.xml", left)? {
            if let Some(content) = content.and_then(text) {
                let styles = stream("styles.xml", left)?.flatten().and_then(text);
                if let Ok(Some(chart)) = crate::chart::read_chart(&content, styles.as_deref()) {
                    // Its pictures are in its folder, after it in the order.
                    for image in chart.looks.iter().flat_map(|looks| &looks.fill_images) {
                        let own = image.href.strip_prefix("./").unwrap_or(&image.href);
                        let own = format!("{folder}/{own}");
                        if place(&archive, &own).is_some() {
                            hrefs.insert(own);
                        }
                    }
                    document.charts.push((href.clone(), chart));
                } else if let Ok(Some(mathml)) = crate::formula::read_formula(&content) {
                    // An equation (W104).
                    document.formulas.push((href.clone(), mathml));
                }
            }
            continue;
        }
        let file = place(&archive, path).and_then(|place| archive.by_index(place).ok());
        let Some(file) = file else {
            unread.push((href, Unread::Missing));
            continue;
        };
        match file_within(file, left)? {
            Some(bytes) => document.pictures.push((href, bytes.into())),
            None => unread.push((href, Unread::TooLarge)),
        }
    }
    // The pages captured to insert again (EST-20), in order.
    let mut captures: Vec<(usize, String)> = archive
        .file_names()
        .filter_map(|name| {
            let name = name.ok()?;
            let n = name
                .strip_prefix(CAPTURES)?
                .strip_suffix(".odt")?
                .parse::<usize>()
                .ok()?;
            Some((n, name.into_owned()))
        })
        .collect();
    captures.sort();
    let captured = captures.len();
    // One that cannot be read is left out, and so are those past the
    // most a document keeps.
    for (_, name) in captures.into_iter().take(MAX_CAPTURES) {
        let Ok(file) = archive.by_name(&name) else {
            continue;
        };
        if let Ok(Some(bytes)) = file_within(file, left) {
            document.captures.push(bytes);
        }
    }
    let lost = captured - document.captures.len();
    if lost > 0 {
        document.skipped.push(("capture".to_owned(), lost));
    }
    // The embedded objects that are not charts are left out.
    let charts = document.charts.iter().map(|(href, _)| href.as_str());
    let formulas = document.formulas.iter().map(|(href, _)| href.as_str());
    let read: HashSet<&str> = charts.chain(formulas).collect();
    let lost = objects(&document)
        .flat_map(|o| o.embedded())
        .filter(|href| !read.contains(href))
        .count();
    let embedded: HashSet<&str> = objects(&document).flat_map(|o| o.embedded()).collect();
    unread.retain(|(href, _)| !embedded.contains(href.as_str()));
    document.unread = unread;
    if lost > 0 {
        match document.skipped.iter_mut().find(|(n, _)| n == "object") {
            Some((_, count)) => *count += lost,
            None => document.skipped.push(("object".to_owned(), lost)),
        }
    }
    Ok(document)
}

/// The drawing objects of a document, wherever they are: on its pages, in
/// its text, on its sheets and in their cells, on its slides, and in its
/// headers and footers.
fn objects(document: &TextDocument) -> impl Iterator<Item = &crate::draw::DrawObject> {
    document
        .page_objects
        .iter()
        .chain(document.page_templates.iter().flat_map(|t| &t.objects))
        .chain(document.body.iter().flat_map(|p| p.all_objects()))
        .chain(
            document
                .sheets
                .iter()
                .flatten()
                .flat_map(|s| s.shapes.iter().chain(s.grid.objects())),
        )
        .chain(document.slides.iter().flatten().flat_map(|s| &s.shapes))
        .chain(
            std::iter::once(&document.master)
                .chain(document.masters.iter().map(|(_, m)| m))
                .flat_map(|m| {
                    m.objects
                        .iter()
                        .chain(m.paragraphs().flat_map(|p| p.all_objects()))
                }),
        )
}

/// Writes a text document as the bytes of an ODT package.
pub fn write_odt(document: &TextDocument) -> Result<Vec<u8>, OdfError> {
    write_odt_with_thumbnail(document, None)
}

/// The folder of the pages captured to insert again (EST-20).
const CAPTURES: &str = "Desk/Captures/";

/// The most pages captured that a document keeps (EST-20).
pub const MAX_CAPTURES: usize = 64;

/// The path of the preview of a package, which file managers show.
pub const THUMBNAIL: &str = "Thumbnails/thumbnail.png";

/// Writes a text document (ODT) with a preview of its first page, a PNG
/// image at most 256 pixels wide or high, as ODF recommends.
pub fn write_odt_with_thumbnail(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, OdfError> {
    write_package(document, thumbnail, MEDIA_TYPE)
}

/// Writes a spreadsheet (ODS), whose body is its `sheets`, with a preview
/// of its first sheet (SF-13).
pub fn write_ods_with_thumbnail(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, OdfError> {
    write_package(document, thumbnail, crate::SPREADSHEET_TYPE)
}

/// Writes a spreadsheet template (OTS), as [`write_ods_with_thumbnail`]
/// writes a spreadsheet (SF-14).
pub fn write_ots_with_thumbnail(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, OdfError> {
    write_package(document, thumbnail, SPREADSHEET_TEMPLATE_TYPE)
}

/// Writes a text template (OTT) with a preview of its first page, as
/// [`write_odt_with_thumbnail`] writes a document (DOC-13).
pub fn write_ott_with_thumbnail(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
) -> Result<Vec<u8>, OdfError> {
    write_package(document, thumbnail, TEMPLATE_MEDIA_TYPE)
}

/// Whether a package is a template of text, of a spreadsheet or of a
/// presentation, by its `mimetype`.
pub fn is_template(bytes: &[u8]) -> bool {
    ZipArchive::new(Cursor::new(bytes))
        .ok()
        .and_then(|mut archive| stream(&mut archive, "mimetype").ok().flatten())
        .is_some_and(|media_type| {
            [
                TEMPLATE_MEDIA_TYPE,
                SPREADSHEET_TEMPLATE_TYPE,
                crate::PRESENTATION_TEMPLATE_TYPE,
            ]
            .contains(&media_type.trim())
        })
}

/// The preview of the first page that a package keeps, a PNG image.
pub fn thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    thumbnail_in(Cursor::new(bytes))
}

/// The preview of the first page that the package `path` keeps, read
/// without reading the rest of it.
pub fn thumbnail_at(path: &std::path::Path) -> Option<Vec<u8>> {
    thumbnail_in(std::fs::File::open(path).ok()?)
}

fn thumbnail_in(reader: impl Read + std::io::Seek) -> Option<Vec<u8>> {
    let mut archive = ZipArchive::new(reader).ok()?;
    let file = archive.by_name(THUMBNAIL).ok()?;
    // A preview is at most 256 pixels a side: a few hundred kilobytes.
    const MAX_PREVIEW: u64 = 4 << 20;
    let mut png = Vec::new();
    file.take(MAX_PREVIEW + 1).read_to_end(&mut png).ok()?;
    (png.len() as u64 <= MAX_PREVIEW && png.starts_with(b"\x89PNG")).then_some(png)
}

fn write_package(
    document: &TextDocument,
    thumbnail: Option<&[u8]>,
    media_type: &str,
) -> Result<Vec<u8>, OdfError> {
    let streams = write_streams(document);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    // The media type comes first and uncompressed, so that it can be read
    // at a fixed offset.
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored)?;
    zip.write_all(media_type.as_bytes())?;
    for (name, text) in [
        ("content.xml", &streams.content),
        ("styles.xml", &streams.styles),
        ("meta.xml", &streams.meta),
        (
            "META-INF/manifest.xml",
            &manifest(
                media_type,
                thumbnail.is_some(),
                streams.settings.is_some(),
                &document.pictures,
                &document.charts,
                &document.formulas,
                document.captures.len(),
            ),
        ),
    ] {
        zip.start_file(name, deflated)?;
        zip.write_all(text.as_bytes())?;
    }
    if let Some(settings) = &streams.settings {
        zip.start_file("settings.xml", deflated)?;
        zip.write_all(settings.as_bytes())?;
    }
    for (href, chart) in &document.charts {
        let folder = href
            .strip_prefix("./")
            .unwrap_or(href)
            .trim_end_matches('/');
        let (content, styles) = crate::chart::write_chart(chart);
        for (name, text) in [("content.xml", content), ("styles.xml", styles)] {
            zip.start_file(format!("{folder}/{name}"), deflated)?;
            zip.write_all(text.as_bytes())?;
        }
    }
    for (href, mathml) in &document.formulas {
        let folder = href
            .strip_prefix("./")
            .unwrap_or(href)
            .trim_end_matches('/');
        zip.start_file(format!("{folder}/content.xml"), deflated)?;
        zip.write_all(crate::formula::write_formula(mathml).as_bytes())?;
    }
    for (path, bytes) in &document.pictures {
        // Pictures are compressed already.
        zip.start_file(path.as_str(), stored)?;
        zip.write_all(bytes)?;
    }
    for (n, bytes) in document.captures.iter().enumerate() {
        // A package is compressed already.
        zip.start_file(format!("{CAPTURES}{}.odt", n + 1), stored)?;
        zip.write_all(bytes)?;
    }
    if let Some(png) = thumbnail {
        // PNG is compressed already.
        zip.start_file(THUMBNAIL, stored)?;
        zip.write_all(png)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// The media type of a picture, by the extension of its path.
fn picture_type(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("heic" | "heif") => "image/heic",
        Some("tif" | "tiff") => "image/tiff",
        Some("pdf") => "application/pdf",
        Some("usdz") => "model/vnd.usdz+zip",
        Some("glb") => "model/gltf-binary",
        Some("gltf") => "model/gltf+json",
        Some("mov") => "video/quicktime",
        Some("mp4") => "video/mp4",
        Some("m4a") => "audio/mp4",
        Some("mp3") => "audio/mpeg",
        Some("aif" | "aiff") => "audio/aiff",
        Some("wav") => "audio/wav",
        Some("ogg") => "application/ogg",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

fn manifest(
    media_type: &str,
    thumbnail: bool,
    settings: bool,
    pictures: &[(String, std::sync::Arc<[u8]>)],
    charts: &[(String, crate::chart::ChartDocument)],
    formulas: &[(String, String)],
    captures: usize,
) -> String {
    let mut w = crate::xml::Writer::new();
    w.start("manifest:manifest")
        .attr("xmlns:manifest", crate::ns::MANIFEST)
        .attr("manifest:version", VERSION);
    w.start("manifest:file-entry")
        .attr("manifest:full-path", "/")
        .attr("manifest:version", VERSION)
        .attr("manifest:media-type", media_type)
        .end();
    let streams = ["content.xml", "styles.xml", "meta.xml", "settings.xml"];
    for path in streams.iter().take(if settings { 4 } else { 3 }) {
        w.start("manifest:file-entry")
            .attr("manifest:full-path", path)
            .attr("manifest:media-type", "text/xml")
            .end();
    }
    if thumbnail {
        w.start("manifest:file-entry")
            .attr("manifest:full-path", THUMBNAIL)
            .attr("manifest:media-type", "image/png")
            .end();
    }
    for (href, _) in charts {
        let folder = href
            .strip_prefix("./")
            .unwrap_or(href)
            .trim_end_matches('/');
        w.start("manifest:file-entry")
            .attr("manifest:full-path", &format!("{folder}/"))
            .attr("manifest:version", VERSION)
            .attr("manifest:media-type", crate::chart::CHART_TYPE)
            .end();
        for name in ["content.xml", "styles.xml"] {
            w.start("manifest:file-entry")
                .attr("manifest:full-path", &format!("{folder}/{name}"))
                .attr("manifest:media-type", "text/xml")
                .end();
        }
    }
    for (href, _) in formulas {
        let folder = href
            .strip_prefix("./")
            .unwrap_or(href)
            .trim_end_matches('/');
        w.start("manifest:file-entry")
            .attr("manifest:full-path", &format!("{folder}/"))
            .attr("manifest:version", VERSION)
            .attr("manifest:media-type", crate::formula::FORMULA_TYPE)
            .end();
        w.start("manifest:file-entry")
            .attr("manifest:full-path", &format!("{folder}/content.xml"))
            .attr("manifest:media-type", "text/xml")
            .end();
    }
    for (path, _) in pictures {
        w.start("manifest:file-entry")
            .attr("manifest:full-path", path)
            .attr("manifest:media-type", picture_type(path))
            .end();
    }
    for n in 1..=captures {
        w.start("manifest:file-entry")
            .attr("manifest:full-path", &format!("{CAPTURES}{n}.odt"))
            .attr("manifest:media-type", MEDIA_TYPE)
            .end();
    }
    w.end();
    w.finish()
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Reader for Apple iWork '09 documents, and for those of the current
//! Pages.
//!
//! This crate reads the XML inside Pages, Numbers and Keynote documents
//! saved by iWork '09 into a typed tree that follows the files
//! closely. The documents of the current Pages, archives of objects in
//! place of XML, are read by [`iwa`] into the same tree (W169). The mapping from that tree to the Desk document model lives in
//! `desk-filters`.
//!
//! So far it reads the body text of Pages documents, with its paragraph
//! and character styles, the paper and margins and the document
//! information (DOC-22). The [`sf`] vocabulary is shared by the three
//! apps, so Numbers and Keynote will reuse it.
//!
//! Like the other format libraries, this crate is licensed under the
//! MPL-2.0 so that other programs can reuse it. For the same reason it must
//! not depend on the other Desk crates, which are GPL-3.0-or-later. The CI
//! checks this rule.

#![forbid(unsafe_code)]
// A file read is never trusted, so the library neither indexes without a
// check nor unwraps: either would close the app on a malformed file
// (D-028). Tests may, where a panic is the failure they report.
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]
#![cfg_attr(test, allow(clippy::indexing_slicing, clippy::unwrap_used))]

mod error;
pub mod iwa;
pub mod ns;
mod package;
pub mod pages;
pub mod sf;
mod xml;

use std::path::Path;

pub use error::IworkError;
pub use package::{INDEX, INDEX_GZ, MAX_INDEX, read_index, read_index_at};
pub use pages::{Outliner, PagesDocument, parse_pages};

/// Reads a Pages document from the bytes of a flat file or of its index,
/// with the files of the package that it uses.
pub fn read_pages(bytes: &[u8]) -> Result<PagesDocument, IworkError> {
    if !bytes.starts_with(b"PK\x03\x04") {
        return parse_pages(&read_index(bytes)?);
    }
    read_zip(&mut zip::ZipArchive::new(std::io::Cursor::new(bytes))?)
}

/// Reads a Pages document from a flat file, opening the zip once for the
/// index and every file.
fn read_zip<R: std::io::Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
) -> Result<PagesDocument, IworkError> {
    if let Some(objects) = zip_archives(archive)? {
        return iwa::pages::read(&objects);
    }
    let mut document = parse_pages(&package::zip_index(archive)?)?;
    for name in document.file_paths() {
        if let Some(file) = package::zip_file(archive, &name) {
            document.files.push((name, file));
        }
    }
    Ok(document)
}

/// Reads a Pages document on disk, a package folder or a flat file, with
/// the files of the package that it uses.
pub fn read_pages_at(path: &Path) -> Result<PagesDocument, IworkError> {
    if path.is_dir() && path.join("Index.zip").is_file() {
        let bytes =
            package::read_file_at(path, "Index.zip").ok_or(IworkError::Missing("Index.zip"))?;
        let mut index = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let objects = zip_archives(&mut index)?.ok_or(IworkError::Missing("Index"))?;
        return iwa::pages::read(&objects);
    }
    if !path.is_dir() {
        return match package::open_zip(path)? {
            Some(mut archive) => read_zip(&mut archive),
            None => parse_pages(&read_index_at(path)?),
        };
    }
    let mut document = parse_pages(&read_index_at(path)?)?;
    for name in document.file_paths() {
        if let Some(file) = package::read_file_at(path, &name) {
            document.files.push((name, file));
        }
    }
    Ok(document)
}

/// The objects of the archives of a flat file of the current apps, or
/// of the `Index.zip` of their package: the `.iwa` files of its `Index`
/// folder, at the root or in the one folder the package was zipped from,
/// or those of an `Index.zip` inside it. `None` when it has none, as a
/// file of Pages '09.
fn zip_archives<R: std::io::Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
) -> Result<Option<iwa::Archive>, IworkError> {
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(|name| name.into_owned()))
        .collect();
    let in_index = |name: &str| {
        let name = match name.split_once('/') {
            Some((_, rest)) if !name.starts_with("Index/") => rest,
            _ => name,
        };
        name.starts_with("Index/") && name.ends_with(".iwa")
    };
    let archives: Vec<&String> = names.iter().filter(|n| in_index(n)).collect();
    if archives.is_empty() {
        let nested = names.iter().find(|n| {
            *n == "Index.zip"
                || n.split_once('/')
                    .is_some_and(|(_, rest)| rest == "Index.zip")
        });
        return match nested.and_then(|name| package::zip_file(archive, name)) {
            Some(bytes) => zip_archives(&mut zip::ZipArchive::new(std::io::Cursor::new(bytes))?),
            None => Ok(None),
        };
    }
    let mut objects = iwa::Archive::new();
    // The document first, whose objects win over copies elsewhere.
    let mut archives = archives;
    archives.sort_by_key(|n| (!n.ends_with("/Document.iwa"), n.as_str().to_owned()));
    for name in archives {
        let file = archive.by_name(name)?;
        objects.add(&package::limited(file)?)?;
    }
    Ok(Some(objects))
}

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

pub mod drawables;
mod error;
pub mod iwa;
pub mod ns;
mod package;
pub mod pages;
pub mod sf;
pub mod tables;
pub mod text;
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
    read_zip(
        &mut zip::ZipArchive::new(std::io::Cursor::new(bytes))?,
        package::most_files(bytes.len() as u64),
    )
}

/// Reads a Pages document from a flat file, opening the zip once for the
/// index and every file, which take at most the bytes `left`.
fn read_zip<R: std::io::Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    mut left: u64,
) -> Result<PagesDocument, IworkError> {
    if let Some(objects) = zip_archives(archive, false)? {
        let names: Vec<String> = archive
            .file_names()
            .filter_map(|name| name.ok().map(|name| name.into_owned()))
            .collect();
        let mut document = iwa::pages::read_with(&objects, &|path| {
            names.iter().any(|n| package::zip_name_is(n, path))
        })?;
        for name in document.file_paths() {
            if let Some(file) = package::zip_file(archive, &name, &mut left) {
                document.files.push((name, file));
            }
        }
        return Ok(document);
    }
    let mut document = parse_pages(&package::zip_index(archive)?)?;
    for name in document.file_paths() {
        if let Some(file) = package::zip_file(archive, &name, &mut left) {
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
        let objects = zip_archives(&mut index, true)?.ok_or(IworkError::Missing("Index"))?;
        return package_files(
            path,
            iwa::pages::read_with(&objects, &|p| package::file_at(path, p))?,
        );
    }
    if path.is_dir() && path.join("Index").is_dir() {
        let objects = folder_archives(path)?;
        return package_files(
            path,
            iwa::pages::read_with(&objects, &|p| package::file_at(path, p))?,
        );
    }
    if !path.is_dir() {
        return match package::open_zip(path)? {
            Some(mut archive) => {
                let size = std::fs::metadata(path).map_or(0, |m| m.len());
                read_zip(&mut archive, package::most_files(size))
            }
            None => parse_pages(&read_index_at(path)?),
        };
    }
    package_files(path, parse_pages(&read_index_at(path)?)?)
}

/// A document with the files of its package folder that it uses.
fn package_files(path: &Path, mut document: PagesDocument) -> Result<PagesDocument, IworkError> {
    let mut left = package::MOST_IN_FOLDER;
    for name in document.file_paths() {
        if let Some(file) = package::read_file_within(path, &name, &mut left) {
            document.files.push((name, file));
        }
    }
    Ok(document)
}

/// The objects of the archives of a flat file of the current apps, or
/// of the `Index.zip` of their package: the `.iwa` files of its `Index`
/// folder, at the root or in the one folder the package was zipped from,
/// or those of an `Index.zip` inside it, which is not looked into again
/// (`nested`). `None` when it has none, as a file of Pages '09.
fn zip_archives<R: std::io::Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    nested: bool,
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
    let mut archives: Vec<&String> = names.iter().filter(|n| in_index(n)).collect();
    if archives.is_empty() {
        if nested {
            return Ok(None);
        }
        let inner = names.iter().find(|n| {
            *n == "Index.zip"
                || n.split_once('/')
                    .is_some_and(|(_, rest)| rest == "Index.zip")
        });
        let mut left = MAX_INDEX;
        return match inner.and_then(|name| package::zip_file(archive, name, &mut left)) {
            Some(bytes) => zip_archives(
                &mut zip::ZipArchive::new(std::io::Cursor::new(bytes))?,
                true,
            ),
            None => Ok(None),
        };
    }
    // The document first, whose objects win over copies elsewhere.
    archives.sort_by_key(|n| (!n.ends_with("/Document.iwa"), n.as_str().to_owned()));
    let mut objects = iwa::Archive::new();
    for name in archives {
        let document = name.ends_with("/Document.iwa");
        let read = archive
            .by_name(name)
            .map_err(IworkError::from)
            .and_then(|file| package::limited_as(file, "an archive"))
            .and_then(|bytes| objects.add(&bytes));
        add_or_count(&mut objects, read, document)?;
    }
    Ok(Some(objects))
}

/// The objects of the archives of a package folder whose `Index` is a
/// folder, as the current apps may leave it.
fn folder_archives(package: &Path) -> Result<iwa::Archive, IworkError> {
    let mut names = Vec::new();
    let mut folders = vec![String::from("Index")];
    // A few levels, as the apps make them, and no more.
    for _ in 0..4 {
        let mut deeper = Vec::new();
        for folder in folders {
            let Ok(entries) = std::fs::read_dir(package.join(&folder)) else {
                continue;
            };
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().to_str().map(|n| format!("{folder}/{n}")) else {
                    continue;
                };
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => deeper.push(name),
                    Ok(kind) if kind.is_file() && name.ends_with(".iwa") => names.push(name),
                    _ => {}
                }
            }
        }
        folders = deeper;
    }
    names.sort_by_key(|n| (n != "Index/Document.iwa", n.clone()));
    let mut objects = iwa::Archive::new();
    for name in names {
        let document = name == "Index/Document.iwa";
        let read = package::read_file_at(package, &name)
            .ok_or(IworkError::Missing("an archive"))
            .and_then(|bytes| objects.add(&bytes));
        add_or_count(&mut objects, read, document)?;
    }
    Ok(objects)
}

/// An archive that cannot be read is left out, and counted, unless it is
/// the one of the document.
fn add_or_count(
    objects: &mut iwa::Archive,
    read: Result<(), IworkError>,
    document: bool,
) -> Result<(), IworkError> {
    match read {
        Err(error) if document => Err(error),
        Err(_) => {
            objects.damaged += 1;
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

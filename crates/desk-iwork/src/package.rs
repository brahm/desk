// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The package of a document: a folder, or a flat file zipped from one,
//! with the document in `index.xml`, usually compressed with gzip.

use std::collections::{HashMap, hash_map};
use std::fs;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use flate2::read::GzDecoder;
use zip::ZipArchive;

use crate::error::IworkError;

/// The name of the index.
pub const INDEX: &str = "index.xml";

/// The name of the compressed index.
pub const INDEX_GZ: &str = "index.xml.gz";

/// The largest index read, uncompressed, so that a small malicious file
/// cannot take all the memory.
pub const MAX_INDEX: u64 = 256 << 20;

/// The most bytes that the pictures and movies of a package of this size
/// may take together, uncompressed, for the same reason. Those of a
/// person are compressed already, and grow little.
pub(crate) fn most_files(package: u64) -> u64 {
    (512 << 20).max(package.saturating_mul(4))
}

/// What the files of a package folder may take together. Its links can
/// name one file many times.
pub(crate) const MOST_IN_FOLDER: u64 = 2 << 30;

/// Reads a file of at most [`MAX_INDEX`] bytes and of what is `left`,
/// from which it takes its size.
fn within(reader: impl Read, left: &mut u64) -> Option<Vec<u8>> {
    let most = MAX_INDEX.min(*left);
    let mut bytes = Vec::new();
    let read = reader.take(most + 1).read_to_end(&mut bytes);
    let size = bytes.len() as u64;
    *left = left.saturating_sub(size);
    (read.is_ok() && size <= most).then_some(bytes)
}

const ZIP_MAGIC: &[u8] = b"PK\x03\x04";
const GZIP_MAGIC: &[u8] = &[0x1f, 0x8b];

/// Reads at most [`MAX_INDEX`] bytes.
pub(crate) fn limited(reader: impl Read) -> Result<Vec<u8>, IworkError> {
    limited_as(reader, INDEX)
}

/// Reads at most [`MAX_INDEX`] bytes of the file of this name.
pub(crate) fn limited_as(reader: impl Read, name: &'static str) -> Result<Vec<u8>, IworkError> {
    let mut bytes = Vec::new();
    reader.take(MAX_INDEX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INDEX {
        return Err(IworkError::TooLarge(name));
    }
    Ok(bytes)
}

/// The text of an index, from its bytes, compressed or not.
fn index_text(bytes: &[u8]) -> Result<String, IworkError> {
    let bytes = if bytes.starts_with(GZIP_MAGIC) {
        limited(GzDecoder::new(bytes))?
    } else {
        bytes.to_vec()
    };
    String::from_utf8(bytes).map_err(|_| IworkError::Malformed(format!("{INDEX} is not UTF-8")))
}

/// The text of the index of a document, from the bytes of a flat file (a
/// zip of the package), of an `index.xml.gz` or of an `index.xml`.
pub fn read_index(bytes: &[u8]) -> Result<String, IworkError> {
    if !bytes.starts_with(ZIP_MAGIC) {
        return index_text(bytes);
    }
    zip_index(&mut ZipArchive::new(Cursor::new(bytes))?)
}

/// The text of the index of a flat file.
pub(crate) fn zip_index<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Result<String, IworkError> {
    // The index at the root, or in the one folder that the package was
    // zipped from.
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(|name| name.into_owned()))
        .collect();
    let name = names
        .iter()
        .filter(|name| {
            let file = name.rsplit('/').next().unwrap_or(name);
            (file == INDEX || file == INDEX_GZ) && name.matches('/').count() <= 1
        })
        .min_by_key(|name| (name.matches('/').count(), name.ends_with(".gz")))
        .cloned()
        .ok_or(IworkError::Missing(INDEX))?;
    let file = archive.by_name(&name)?;
    index_text(&limited(file)?)
}

/// A flat file on disk, opened as a zip; `None` when the file is not one,
/// and is then an index by itself.
///
/// The zip is read from the file as it is needed, not loaded whole: a
/// flat file with a movie in it can be far larger than the largest index.
pub(crate) fn open_zip(
    path: &Path,
) -> Result<Option<ZipArchive<std::io::BufReader<fs::File>>>, IworkError> {
    let mut file = fs::File::open(path)?;
    let mut magic = [0; 4];
    let zip = file.read(&mut magic)? == magic.len() && magic == ZIP_MAGIC;
    if !zip {
        return Ok(None);
    }
    file.rewind()?;
    Ok(Some(ZipArchive::new(std::io::BufReader::new(file))?))
}

/// The text of the index of a document on disk: a package folder or a
/// flat file.
pub fn read_index_at(path: &Path) -> Result<String, IworkError> {
    if !path.is_dir() {
        return match open_zip(path)? {
            Some(mut archive) => zip_index(&mut archive),
            None => index_text(&limited(fs::File::open(path)?)?),
        };
    }
    for name in [INDEX_GZ, INDEX] {
        // Read as the other files of the folder are: a link that leads
        // out of the package is not followed.
        if path.join(name).is_file()
            && let Some(bytes) = read_file_at(path, name)
        {
            return index_text(&bytes);
        }
    }
    Err(IworkError::Missing(INDEX))
}

/// Whether a path names a file inside the package: relative, without
/// going up.
fn inside(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && name.split('/').all(|part| part != ".." && !part.is_empty())
}

/// The entry of a flat file of each path in the package: at the root, or
/// in the one folder that the package was zipped from.
pub(crate) type Entries = HashMap<String, String>;

/// The entries of an open flat file, read once for every file looked for.
pub(crate) fn zip_entries<R: Read + Seek>(archive: &ZipArchive<R>) -> Entries {
    let mut entries = Entries::new();
    let names = archive.file_names().filter_map(|name| name.ok());
    for entry in names.map(|name| name.into_owned()) {
        let inner = entry.split_once('/').map(|(_, rest)| rest.to_owned());
        for path in inner.into_iter().chain([entry.clone()]) {
            // The shorter entry is that at the root.
            match entries.entry(path) {
                hash_map::Entry::Occupied(mut kept) if entry.len() < kept.get().len() => {
                    kept.insert(entry.clone());
                }
                hash_map::Entry::Occupied(_) => {}
                hash_map::Entry::Vacant(free) => {
                    free.insert(entry.clone());
                }
            }
        }
    }
    entries
}

/// A file of an open flat file, by its path in the package, at most
/// [`MAX_INDEX`] bytes and what is `left`; `None` when there is none.
pub(crate) fn zip_file<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entries: &Entries,
    name: &str,
    left: &mut u64,
) -> Option<Vec<u8>> {
    if !inside(name) {
        return None;
    }
    within(archive.by_name(entries.get(name)?).ok()?, left)
}

/// Whether a package folder has a file at this path that
/// [`read_file_at`] reads.
pub fn file_at(package: &Path, name: &str) -> bool {
    inside(name)
        && fs::canonicalize(package).is_ok_and(|root| {
            fs::canonicalize(package.join(name)).is_ok_and(|p| p.starts_with(&root) && p.is_file())
        })
}

/// A file of a package folder, by its path in the package.
///
/// A link inside the folder that leads out of it is not followed: a
/// package received from someone else could otherwise carry a link named
/// as a picture to any file of the user, such as a key, which would come
/// into the document and leave with it when it is saved and sent.
pub fn read_file_at(package: &Path, name: &str) -> Option<Vec<u8>> {
    let mut left = MAX_INDEX;
    read_file_within(package, name, &mut left)
}

/// A file of a package folder, as [`read_file_at`], of at most what is
/// `left`.
pub(crate) fn read_file_within(package: &Path, name: &str, left: &mut u64) -> Option<Vec<u8>> {
    if !inside(name) {
        return None;
    }
    let root = fs::canonicalize(package).ok()?;
    let path = fs::canonicalize(package.join(name)).ok()?;
    if !path.starts_with(&root) {
        return None;
    }
    within(fs::File::open(path).ok()?, left)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use zip::write::SimpleFileOptions;

    use super::*;

    const XML: &str = "<?xml version=\"1.0\"?><sl:document/>";

    fn gzip(text: &str) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn reads_plain_and_compressed_indexes() {
        assert_eq!(read_index(XML.as_bytes()).unwrap(), XML);
        assert_eq!(read_index(&gzip(XML)).unwrap(), XML);
    }

    #[test]
    fn reads_the_index_of_a_flat_file() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        zip.start_file("QuickLook/Thumbnail.jpg", options).unwrap();
        zip.start_file("index.xml.gz", options).unwrap();
        zip.write_all(&gzip(XML)).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert_eq!(read_index(&bytes).unwrap(), XML);
    }

    #[test]
    fn a_file_at_the_root_wins_over_one_in_a_folder() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["Doc/a.png", "Doc/b.png", "a.png"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        let mut archive = ZipArchive::new(zip.finish().unwrap()).unwrap();
        let entries = zip_entries(&archive);
        let mut read = |name| zip_file(&mut archive, &entries, name, &mut 100);
        assert_eq!(read("a.png").unwrap(), b"a.png");
        assert_eq!(read("b.png").unwrap(), b"Doc/b.png");
        assert_eq!(read("Doc/a.png").unwrap(), b"Doc/a.png");
        assert_eq!(read("c.png"), None);
        assert_eq!(read("../a.png"), None);
    }

    #[test]
    fn refuses_a_zip_without_an_index() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("other.xml", SimpleFileOptions::default())
            .unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(matches!(read_index(&bytes), Err(IworkError::Missing(_))));
    }

    #[test]
    fn the_files_of_a_package_share_what_they_may_take() {
        // B-185: each was bounded alone, and a package of many small files
        // that grow took all the memory.
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["a.png", "b.png", "c.png"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(&[0; 1000]).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let mut archive = ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let entries = zip_entries(&archive);
        let mut left = 2500;
        let mut size = |name| zip_file(&mut archive, &entries, name, &mut left).map(|f| f.len());
        assert_eq!(size("a.png"), Some(1000));
        assert_eq!(size("b.png"), Some(1000));
        assert_eq!(size("c.png"), None);
        assert_eq!(most_files(10), 512 << 20);
        assert_eq!(most_files(1 << 30), 4 << 30);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_a_package_folder_is_not_followed() {
        // Security review of batch 1: a link in a package folder named as
        // a picture read whatever file it pointed to.
        let dir = std::env::temp_dir().join(format!("desk-link-{}", std::process::id()));
        let package = dir.join("doc.pages");
        std::fs::create_dir_all(package.join("Contents")).unwrap();
        std::fs::write(dir.join("secret"), b"key").unwrap();
        std::fs::write(package.join("Contents/inside.png"), b"png").unwrap();
        std::os::unix::fs::symlink(dir.join("secret"), package.join("out.png")).unwrap();
        std::os::unix::fs::symlink("Contents/inside.png", package.join("in.png")).unwrap();
        assert_eq!(read_file_at(&package, "out.png"), None);
        // The names of one file take its size each time (B-185).
        let mut left = 5;
        assert!(read_file_within(&package, "in.png", &mut left).is_some());
        assert!(read_file_within(&package, "./in.png", &mut left).is_none());
        std::os::unix::fs::symlink(dir.join("secret"), package.join("index.xml")).unwrap();
        assert!(read_index_at(&package).is_err());
        assert_eq!(
            read_file_at(&package, "in.png").as_deref(),
            Some(&b"png"[..])
        );
        assert_eq!(
            read_file_at(&package, "Contents/inside.png").as_deref(),
            Some(&b"png"[..])
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

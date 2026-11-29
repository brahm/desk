// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The package of a document: a folder, or a flat file zipped from one,
//! with the document in `index.xml`, usually compressed with gzip.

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

/// A file of an open flat file, by its path in the package, at most
/// [`MAX_INDEX`] bytes; `None` when there is none.
pub(crate) fn zip_file<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    if !inside(name) {
        return None;
    }
    // At the root, or in the one folder that the package was zipped from.
    let path = archive
        .file_names()
        .filter_map(|path| path.ok().map(|path| path.into_owned()))
        .filter(|path| zip_name_is(path, name))
        .min_by_key(String::len)?;
    limited(archive.by_name(&path).ok()?).ok()
}

/// Whether a package folder has a file at this path that
/// [`read_file_at`] reads.
pub fn file_at(package: &Path, name: &str) -> bool {
    inside(name)
        && fs::canonicalize(package).is_ok_and(|root| {
            fs::canonicalize(package.join(name)).is_ok_and(|p| p.starts_with(&root) && p.is_file())
        })
}

/// Whether a name of a flat file is this path of the package, at the
/// root or in the one folder that the package was zipped from.
pub(crate) fn zip_name_is(path: &str, name: &str) -> bool {
    path == name || path.split_once('/').is_some_and(|(_, rest)| rest == name)
}

/// A file of a package folder, by its path in the package.
///
/// A link inside the folder that leads out of it is not followed: a
/// package received from someone else could otherwise carry a link named
/// as a picture to any file of the user, such as a key, which would come
/// into the document and leave with it when it is saved and sent.
pub fn read_file_at(package: &Path, name: &str) -> Option<Vec<u8>> {
    if !inside(name) {
        return None;
    }
    let root = fs::canonicalize(package).ok()?;
    let path = fs::canonicalize(package.join(name)).ok()?;
    if !path.starts_with(&root) {
        return None;
    }
    limited(fs::File::open(path).ok()?).ok()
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
    fn refuses_a_zip_without_an_index() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("other.xml", SimpleFileOptions::default())
            .unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(matches!(read_index(&bytes), Err(IworkError::Missing(_))));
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

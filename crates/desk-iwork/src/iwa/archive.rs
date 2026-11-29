// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The objects of a current iWork document, from its archives: the
//! `.iwa` files in its `Index` folder.
//!
//! Each archive, uncompressed, is a sequence of objects. An object starts
//! with the length of its header, as a varint, and the header
//! (`ArchiveInfo`): field 1 the identifier of the object, field 2 each of
//! its messages (`MessageInfo`), with field 1 the type of the message and
//! field 3 the length of its bytes, which follow the header in order.
//! Objects refer to each other by identifier.

use std::collections::HashMap;
use std::ops::Range;

use crate::error::IworkError;
use crate::iwa::proto::{Message, Writer, put_varint};
use crate::iwa::snappy::{self, varint};

/// The objects of a document.
#[derive(Debug, Default)]
pub struct Archive {
    /// Each archive, uncompressed.
    files: Vec<Vec<u8>>,
    /// Each object by its identifier: its type, its archive and where its
    /// messages are in it.
    objects: HashMap<u64, (u32, usize, Range<usize>)>,
    /// What all the archives take, uncompressed.
    size: usize,
    /// How many archives of the document could not be read, and were
    /// left out.
    pub damaged: usize,
}

/// The most that all the archives of a document take, uncompressed.
pub const MAX_ARCHIVES: usize = 512 << 20;

impl Archive {
    /// No objects yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the objects of an archive, from the bytes of its file. Of two
    /// objects with the same identifier, the first is kept.
    pub fn add(&mut self, compressed: &[u8]) -> Result<(), IworkError> {
        let data = snappy::decompress(compressed, MAX_ARCHIVES.saturating_sub(self.size))?;
        self.size += data.len();
        let file = self.files.len();
        let mut at = 0;
        while at < data.len() {
            let Some((length, used)) = data.get(at..).and_then(varint) else {
                break;
            };
            let start = at + used;
            let Some(end) = usize::try_from(length)
                .ok()
                .and_then(|l| start.checked_add(l))
                .filter(|end| *end <= data.len())
            else {
                break;
            };
            let header = Message::new(data.get(start..end).unwrap_or_default());
            // The object is its first message; the others follow it.
            let mut kind = None;
            let mut first = None;
            let mut length = 0usize;
            for info in header.messages(2) {
                let own = info
                    .uint(3)
                    .and_then(|l| usize::try_from(l).ok())
                    .unwrap_or_default();
                if first.is_none() {
                    kind = info.uint(1).and_then(|k| u32::try_from(k).ok());
                    first = Some(own);
                }
                length = length.saturating_add(own);
            }
            let Some(next) = end.checked_add(length).filter(|n| *n <= data.len()) else {
                break;
            };
            if let (Some(id), Some(kind), Some(first)) = (header.uint(1), kind, first) {
                self.objects
                    .entry(id)
                    .or_insert((kind, file, end..end + first));
            }
            at = next;
        }
        self.files.push(data);
        Ok(())
    }

    /// The type and the message of an object.
    pub fn get(&self, id: u64) -> Option<(u32, Message<'_>)> {
        let (kind, file, range) = self.objects.get(&id)?;
        let bytes = self.files.get(*file)?.get(range.clone())?;
        Some((*kind, Message::new(bytes)))
    }

    /// The message of an object of this type.
    pub fn get_of(&self, id: u64, kind: u32) -> Option<Message<'_>> {
        self.get(id).filter(|(k, _)| *k == kind).map(|(_, m)| m)
    }

    /// The identifiers of the objects of a type, in order.
    pub fn of_kind(&self, kind: u32) -> Vec<u64> {
        let mut ids: Vec<u64> = self
            .objects
            .iter()
            .filter(|(_, (k, _, _))| *k == kind)
            .map(|(id, _)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// How many objects there are.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

/// An archive of these objects, each an identifier, a type and its
/// message, compressed as iWork reads it: for the documents of the tests
/// and of tools.
pub fn write_archive(objects: &[(u64, u32, Writer)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (id, kind, message) in objects {
        let message = message.clone().finish();
        let info = Writer::new()
            .uint(1, u64::from(*kind))
            .uint(3, message.len() as u64);
        let header = Writer::new().uint(1, *id).message(2, &info).finish();
        put_varint(&mut data, header.len() as u64);
        data.extend(header);
        data.extend(message);
    }
    snappy::compress(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_objects_it_writes() {
        let bytes = write_archive(&[
            (1, 10000, Writer::new().reference(4, 7)),
            (7, 2001, Writer::new().string(3, "Hello\n")),
        ]);
        let mut archive = Archive::new();
        archive.add(&bytes).unwrap();
        // A second archive with the same identifier does not replace it.
        archive
            .add(&write_archive(&[(7, 2022, Writer::new())]))
            .unwrap();
        assert_eq!(archive.len(), 2);
        let (kind, root) = archive.get(1).unwrap();
        assert_eq!(kind, 10000);
        let text = archive.get_of(root.reference(4).unwrap(), 2001).unwrap();
        assert_eq!(text.string(3), Some("Hello\n"));
        assert!(archive.get_of(7, 2022).is_none());
        assert_eq!(archive.of_kind(2001), [7]);
    }

    #[test]
    fn an_object_is_its_first_message() {
        let mut data = Vec::new();
        let first = Writer::new().string(2, "first").finish();
        let second = Writer::new().string(2, "second").finish();
        let header = Writer::new()
            .uint(1, 5)
            .message(2, &Writer::new().uint(1, 2022).uint(3, first.len() as u64))
            .message(2, &Writer::new().uint(1, 9).uint(3, second.len() as u64))
            .finish();
        put_varint(&mut data, header.len() as u64);
        data.extend(header);
        data.extend(first);
        data.extend(second);
        let mut archive = Archive::new();
        archive.add(&snappy::compress(&data)).unwrap();
        archive
            .add(&write_archive(&[(6, 1, Writer::new())]))
            .unwrap();
        assert_eq!(archive.get_of(5, 2022).unwrap().string(2), Some("first"));
        assert!(archive.get(6).is_some());
    }

    #[test]
    fn an_object_longer_than_its_archive_ends_it() {
        let mut data = Vec::new();
        let info = Writer::new().uint(1, 1).uint(3, 1000);
        let header = Writer::new().uint(1, 5).message(2, &info).finish();
        put_varint(&mut data, header.len() as u64);
        data.extend(header);
        data.extend([1, 2, 3]);
        let mut archive = Archive::new();
        archive.add(&snappy::compress(&data)).unwrap();
        assert!(archive.is_empty());
    }
}

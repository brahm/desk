// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A small list that the user keeps for every document, in a file of the
//! data folder of Desk: the saved fills and My Shapes. The file has a
//! header and one entry a line, its id in hexadecimal, a tab and the entry
//! in words. Lines that this version does not read are kept as they are
//! when the others change.
//!
//! The three apps share the file, so a change holds a lock from the read
//! to the write: two saved at once are both kept.

use std::collections::HashSet;
use std::io::{Error, ErrorKind, Result};
use std::path::Path;

/// What a store keeps on a line.
pub(crate) trait Entry: Sized {
    /// The first line of the file.
    const HEADER: &'static str;
    /// The most entries kept, and the largest file read, in bytes.
    const MAX_SAVED: usize;
    const MAX_FILE: u64;

    /// The entry of the words after its id.
    fn read(id: u64, words: &str) -> Option<Self>;
    fn id(&self) -> u64;
    /// Its words, which [`Entry::read`] reads back.
    fn words(&self) -> String;
}

/// A line of the file.
pub(crate) enum Line<T> {
    Entry(T),
    /// One that this version does not read.
    Other(String),
}

/// The lines of a file, while they are changed.
pub(crate) struct Lines<T>(Vec<Line<T>>);

impl<T: Entry> Lines<T> {
    /// None when there is no file; an error when it cannot be read whole,
    /// so that it is not written over.
    fn read(file: &Path) -> Result<Self> {
        let size = match std::fs::metadata(file) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self(Vec::new())),
            Err(error) => return Err(error),
        };
        if size > T::MAX_FILE {
            return Err(ErrorKind::FileTooLarge.into());
        }
        let text = std::fs::read_to_string(file)?;
        let mut ids = HashSet::new();
        let lines = text.lines().filter(|l| !l.is_empty() && *l != T::HEADER);
        let mut read = |line: &str| {
            let (id, words) = line.split_once('\t')?;
            let id = u64::from_str_radix(id, 16).ok()?;
            if ids.len() >= T::MAX_SAVED || ids.contains(&id) {
                return None;
            }
            let entry = T::read(id, words)?;
            ids.insert(id);
            Some(entry)
        };
        Ok(Self(
            lines
                .map(|l| read(l).map_or_else(|| Line::Other(l.to_owned()), Line::Entry))
                .collect(),
        ))
    }

    fn write(&self, file: &Path) -> Result<()> {
        let mut text = format!("{}\n", T::HEADER);
        for line in &self.0 {
            match line {
                Line::Entry(entry) => {
                    text.push_str(&format!("{:x}\t{}", entry.id(), entry.words()));
                }
                Line::Other(other) => text.push_str(other),
            }
            text.push('\n');
        }
        // A larger file would not be read again, and all that is in it
        // would be lost from view (S-025).
        if text.len() as u64 > T::MAX_FILE {
            return Err(ErrorKind::FileTooLarge.into());
        }
        crate::write_replacing(file, text.as_bytes())
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = &T> {
        self.0.iter().filter_map(|line| match line {
            Line::Entry(entry) => Some(entry),
            Line::Other(_) => None,
        })
    }

    pub(crate) fn entry(&mut self, id: u64) -> Option<&mut T> {
        self.0.iter_mut().find_map(|line| match line {
            Line::Entry(entry) if entry.id() == id => Some(entry),
            _ => None,
        })
    }

    /// Whether it holds as many entries as it keeps.
    pub(crate) fn is_full(&self) -> bool {
        self.entries().count() >= T::MAX_SAVED
    }

    /// An id that no line has, those this version does not read among
    /// them.
    pub(crate) fn free_id(&self) -> u64 {
        let taken: HashSet<u64> = self
            .0
            .iter()
            .filter_map(|line| match line {
                Line::Entry(entry) => Some(entry.id()),
                Line::Other(text) => u64::from_str_radix(text.split('\t').next()?, 16).ok(),
            })
            .collect();
        let mut id = gtk::glib::real_time().unsigned_abs();
        while taken.contains(&id) {
            id = id.wrapping_add(1);
        }
        id
    }

    pub(crate) fn push(&mut self, entry: T) {
        self.0.push(Line::Entry(entry));
    }

    /// Takes an entry out; returns whether it was there.
    pub(crate) fn remove(&mut self, id: u64) -> bool {
        let count = self.0.len();
        self.0
            .retain(|line| !matches!(line, Line::Entry(entry) if entry.id() == id));
        self.0.len() < count
    }
}

/// The entries of a file, in the order they were saved.
pub(crate) fn read<T: Entry>(file: &Path) -> Vec<T> {
    let lines = Lines::read(file).map_or_else(|_| Vec::new(), |lines| lines.0);
    lines
        .into_iter()
        .filter_map(|line| match line {
            Line::Entry(entry) => Some(entry),
            Line::Other(_) => None,
        })
        .collect()
}

/// Changes a file by itself, and writes it when `change` returns
/// something.
pub(crate) fn change<T: Entry, R>(
    file: &Path,
    change: impl FnOnce(&mut Lines<T>) -> Option<R>,
) -> Result<Option<R>> {
    let folder = file.parent().ok_or(Error::from(ErrorKind::InvalidInput))?;
    std::fs::create_dir_all(folder)?;
    // The lock is a file of its own, because the write puts a new file in
    // the place of the other. It goes when the file is closed.
    let lock = std::fs::File::options()
        .create(true)
        .append(true)
        .open(file.with_extension("lock"))?;
    // Some network folders have no locks: what is saved is still kept.
    if let Err(error) = lock.lock()
        && error.kind() != ErrorKind::Unsupported
    {
        return Err(error);
    }
    let mut lines = Lines::read(file)?;
    let done = change(&mut lines);
    if done.is_some() {
        lines.write(file)?;
    }
    Ok(done)
}

/// [`change`] for a command that says only whether it was done; the log
/// says why it could not be.
pub(crate) fn changed<T: Entry>(
    file: &Path,
    edit: impl FnOnce(&mut Lines<T>) -> Option<()>,
) -> bool {
    change(file, edit).unwrap_or_else(|error| {
        gtk::glib::g_warning!("desk", "cannot write {}: {error}", file.display());
        None
    }) == Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Word(u64, String);

    impl Entry for Word {
        const HEADER: &'static str = "# Words 1";
        const MAX_SAVED: usize = 500;
        const MAX_FILE: u64 = 1024 * 1024;

        fn read(id: u64, words: &str) -> Option<Self> {
            Some(Self(id, words.to_owned()))
        }

        fn id(&self) -> u64 {
            self.0
        }

        fn words(&self) -> String {
            self.1.clone()
        }
    }

    /// Two apps that save at once keep what both saved (B-204).
    #[test]
    fn b204_what_is_saved_at_once_is_all_kept() {
        let folder = std::env::temp_dir().join(format!("desk-line-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("words.txt");
        std::thread::scope(|scope| {
            for writer in 0..4 {
                let file = &file;
                scope.spawn(move || {
                    for word in 0..25 {
                        change(file, |lines| {
                            lines.push(Word(lines.free_id(), format!("{writer}-{word}")));
                            Some(())
                        })
                        .unwrap();
                    }
                });
            }
        });
        let mut words: Vec<String> = read::<Word>(&file).into_iter().map(|w| w.1).collect();
        words.sort();
        words.dedup();
        assert_eq!(words.len(), 100);
        // Nothing but the file and its lock is left.
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a text system keeps of the paragraphs it laid out, so that an edit
//! lays out again only what it changed (B-059).

use std::collections::HashMap;

/// The most paragraphs kept laid out, and kept shaped: those of a long
/// book, a few hundred bytes each but for their glyphs. Past it, the half
/// used longest ago is forgotten.
const KEPT_MAX: usize = 20_000;

/// What a text system keeps of the paragraphs laid out, by a hash, up to
/// [`KEPT_MAX`]: past it, the half used longest ago is forgotten, so that
/// a document longer than that still finds most of its paragraphs
/// (B-059).
pub(crate) struct Kept<K, V> {
    entries: HashMap<u64, Vec<(K, V, u64)>>,
    pub(crate) count: usize,
    /// Counts the uses, which date each entry.
    clock: u64,
}

impl<K: PartialEq, V: Clone> Kept<K, V> {
    pub(crate) fn new() -> Self {
        Self {
            entries: HashMap::new(),
            count: 0,
            clock: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.count = 0;
    }

    pub(crate) fn get(&mut self, hash: u64, key: &K) -> Option<V> {
        self.clock += 1;
        let clock = self.clock;
        let (_, value, used) = self
            .entries
            .get_mut(&hash)?
            .iter_mut()
            .find(|(k, _, _)| k == key)?;
        *used = clock;
        Some(value.clone())
    }

    pub(crate) fn insert(&mut self, hash: u64, key: K, value: V) {
        if self.count >= KEPT_MAX {
            let mut uses: Vec<u64> = self
                .entries
                .values()
                .flat_map(|e| e.iter().map(|(_, _, used)| *used))
                .collect();
            let middle = uses.len() / 2;
            let (_, &mut median, _) = uses.select_nth_unstable(middle);
            for entries in self.entries.values_mut() {
                entries.retain(|(_, _, used)| *used > median);
            }
            self.entries.retain(|_, e| !e.is_empty());
            self.count = self.entries.values().map(Vec::len).sum();
        }
        self.clock += 1;
        self.count += 1;
        self.entries
            .entry(hash)
            .or_default()
            .push((key, value, self.clock));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_059_past_its_size_what_was_used_longest_ago_is_forgotten() {
        let mut kept: Kept<u64, u64> = Kept::new();
        for n in 0..KEPT_MAX as u64 {
            kept.insert(n % 7, n, n);
        }
        // The first paragraphs are used again, as the next layout of the
        // document does.
        for n in 0..100 {
            assert_eq!(kept.get(n % 7, &n), Some(n));
        }
        kept.insert(0, u64::MAX, 1);
        assert!(kept.count <= KEPT_MAX / 2 + 2, "{}", kept.count);
        for n in 0..100 {
            assert_eq!(kept.get(n % 7, &n), Some(n), "{n}");
        }
        assert_eq!(kept.get(1, &1000), None);
        assert_eq!(kept.get(0, &u64::MAX), Some(1));
    }
}

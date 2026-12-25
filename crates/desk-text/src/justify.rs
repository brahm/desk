// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the spaces and the letters of a justified line spread (FMT-12).

use crate::measured::Cluster;

/// The widest that each space of a justified line grows before the
/// letters are spread too, in ems of the space (FMT-12).
const WIDEST_SPACE_GROWTH: f32 = 0.5;

/// The most that the gap between two letters of a justified line grows,
/// in ems of the letter; past it the rest goes to the spaces again (FMT-12).
const WIDEST_LETTER_GROWTH: f32 = 0.2892;

/// The widest gap, in ems of the letter, that a reader of a PDF such as
/// Poppler still takes as part of the letter before it, not as a space
/// between words (B-023).
pub(crate) const LETTERS_READ_TOGETHER: f32 = 0.1;

/// How Pages justifies a line, as measured on the reference machine
/// (FMT-12). Each space grows in proportion to its own size, up to half
/// of it. Past that, the letters of the words spread too: before each
/// letter that follows another the gap grows by `l` times the size of the
/// letter, and each space by half its size and half `l` times the size of
/// what follows it, `l` being alike in the whole line and at most 0.2892;
/// past that the spaces take the rest, again in proportion to their size.
/// `size` gives the size of the text of a cluster. Gives, for each cluster
/// from which the text moves, the offset where it starts and how far it
/// and what comes after it move from where Parley put them, with the
/// `given` room alike in the spaces, when Pages has `extra` room to spread;
/// nothing when Parley put them right; and how much each gap between
/// letters grows, in ems of the letter.
pub(crate) fn letter_spread(
    clusters: &[Cluster],
    source: &str,
    given: f32,
    extra: f32,
    size: impl Fn(&Cluster) -> f32,
) -> (Vec<(usize, f32)>, f32) {
    let is_space = |c: &Cluster| source[c.start..].starts_with([' ', '\u{a0}']);
    let words = clusters.iter().filter(|c| is_space(c)).count() as f32;
    if extra <= 0.0 {
        return (Vec::new(), 0.0);
    }
    // The sizes of the spaces, of what follows them and of the letters
    // that follow letters.
    let spaces: f32 = clusters.iter().filter(|c| is_space(c)).map(&size).sum();
    let after_spaces: f32 = clusters
        .windows(2)
        .filter(|p| is_space(&p[0]) && !is_space(&p[1]))
        .map(|p| size(&p[1]))
        .sum();
    let letters: f32 = clusters
        .windows(2)
        .filter(|p| !is_space(&p[0]) && !is_space(&p[1]))
        .map(|p| size(&p[1]))
        .sum();
    // How much each point of a space grows, and each point of a letter.
    let (mut grow, mut between) = (0.0, 0.0);
    if spaces <= 0.0 {
        // A line of one word, as when a word is wider than the line: its
        // letters take all the room, as in Pages '09 and 15.4 (B-023).
        if letters <= 0.0 {
            return (Vec::new(), 0.0);
        }
        between = extra / letters;
    } else {
        grow = extra / spaces;
    }
    if spaces > 0.0 && grow > WIDEST_SPACE_GROWTH && letters > 0.0 {
        between = (extra - WIDEST_SPACE_GROWTH * spaces) / (letters + after_spaces / 2.0);
        grow = WIDEST_SPACE_GROWTH;
        if between > WIDEST_LETTER_GROWTH {
            between = WIDEST_LETTER_GROWTH;
            grow = (extra - between * (letters + after_spaces / 2.0)) / spaces;
        }
    }
    let each = if words > 0.0 { given / words } else { 0.0 };
    let mut moved = 0.0;
    let mut spread = Vec::new();
    let mut previous: Option<&Cluster> = None;
    for cluster in clusters {
        let Some(before) = previous.replace(cluster) else {
            continue;
        };
        moved += match (is_space(before), is_space(cluster)) {
            (false, false) => between * size(cluster),
            (true, false) => grow * size(before) + between * size(cluster) / 2.0 - each,
            // A space after a space, at the end of what is spread.
            (true, true) => grow * size(before) - each,
            (false, true) => continue,
        };
        spread.push((cluster.start, moved));
    }
    if spread.iter().all(|s| s.1.abs() < 1e-3) {
        return (Vec::new(), 0.0);
    }
    (spread, between)
}

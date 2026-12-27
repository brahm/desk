// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The names and the help of the functions in the language of the interface
//! (T106). They are the ones of LibreOffice, which
//! ci/libreoffice-functions.py writes to po/functions; what those files do
//! not have shows in English.

use std::collections::HashMap;
use std::sync::OnceLock;

use desk_model::table::{FunctionInfo, Locale, Writing};

use crate::i18n::{language, tr};

/// The files of po/functions, by their languages.
static FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/functions.rs"));

/// The cells of the lines of a file, by the names of the functions in Desk:
/// the name, what the function gives, and the name and the meaning of each
/// argument.
type Words = HashMap<&'static str, Vec<&'static str>>;

/// The words of a language; none in English.
fn read(language: &str) -> Words {
    let file = FILES.iter().find(|(known, _)| *known == language);
    let lines = file.map_or("", |(_, text)| *text).lines();
    let line = |line: &'static str| {
        let mut cells = line.split('\t');
        Some((cells.next()?, cells.collect()))
    };
    lines.filter_map(line).collect()
}

/// The words of a language, and how its formulas are written with a decimal
/// point and with a comma.
struct Spoken {
    words: Words,
    writings: [Writing; 2],
}

impl Spoken {
    fn new(language: &str) -> Self {
        let words = read(language);
        let names = || words.iter().map(|(name, cells)| (*name, cells[0]));
        let names = || names().filter(|(_, local)| !local.is_empty());
        Self {
            writings: [Writing::new(names(), false), Writing::new(names(), true)],
            words,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The language that a test speaks in place of that of the interface.
    static OF_A_TEST: std::cell::Cell<Option<&'static Spoken>> = const { std::cell::Cell::new(None) };
}

/// Runs a test with the words of a language.
#[cfg(test)]
pub(crate) fn speaking(language: &str, test: impl FnOnce()) {
    OF_A_TEST.set(Some(Box::leak(Box::new(Spoken::new(language)))));
    test();
    OF_A_TEST.set(None);
}

fn spoken() -> &'static Spoken {
    #[cfg(test)]
    if let Some(spoken) = OF_A_TEST.get() {
        return spoken;
    }
    static SPOKEN: OnceLock<Spoken> = OnceLock::new();
    SPOKEN.get_or_init(|| Spoken::new(language()))
}

fn cell(function: &str, at: usize) -> Option<&'static str> {
    let cell = spoken().words.get(function)?.get(at)?;
    Some(*cell).filter(|text| !text.is_empty())
}

/// Where the name of an argument is among the cells of its function.
fn place(info: &FunctionInfo, argument: &str) -> Option<usize> {
    let names = info.names();
    Some(2 + 2 * names.iter().position(|(name, _)| *name == argument)?)
}

/// What a function gives.
pub(crate) fn summary(info: &FunctionInfo) -> String {
    cell(info.name, 1).map_or_else(|| tr(info.summary), str::to_owned)
}

/// The name of an argument.
pub(crate) fn argument<'a>(info: &FunctionInfo, name: &'a str) -> &'a str {
    let at = place(info, name);
    at.and_then(|at| cell(info.name, at)).unwrap_or(name)
}

/// The argument that has a name in the language, as the function has it.
pub(crate) fn argument_called<'a>(info: &FunctionInfo, local: &'a str) -> &'a str {
    let mut names = info.names().into_iter().map(|(name, _)| name);
    let found = names.find(|name| argument(info, name) == local);
    found.unwrap_or(local)
}

/// How a name of the language is put in order.
pub(crate) fn order(name: &str) -> gtk::glib::CollationKey {
    gtk::glib::CollationKey::from(name)
}

/// What an argument is.
pub(crate) fn about(info: &FunctionInfo, name: &str) -> String {
    let at = place(info, name);
    let text = at.and_then(|at| cell(info.name, at + 1));
    text.map_or_else(|| tr(info.about(name)), str::to_owned)
}

/// How the person writes the formulas of a document with a locale.
pub(crate) fn writing(locale: &Locale) -> &'static Writing {
    &spoken().writings[usize::from(locale.decimal == ',')]
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::table::{Formula, function};

    #[test]
    fn t106_every_language_has_its_words() {
        for (language, _) in FILES {
            let Spoken { words, writings } = Spoken::new(language);
            assert!(words.len() > 200, "{language}");
            for (name, cells) in &words {
                let info = function(name).unwrap_or_else(|| panic!("{language} {name}"));
                assert!(
                    cells.len() <= 2 + 2 * info.names().len(),
                    "{language} {name}"
                );
            }
            // T106 AC-2: every example goes to the language and comes back.
            let writing = &writings[1];
            for name in words.keys() {
                let kept = Formula::parse(&format!("={}", function(name).unwrap().example()));
                let kept = kept.unwrap().to_string();
                assert_eq!(writing.read(&writing.show(&kept)), kept, "{language}");
                let local = writing.name(name);
                assert_eq!(writing.function(local).unwrap().name, *name, "{language}");
            }
        }
        assert!(FILES.len() > 35);
        // Each cell has its place.
        let words = read("pt_BR");
        assert_eq!(words["SUM"][0], "SOMA");
        assert_eq!(words["PMT"][2], "Taxa");
        assert_eq!(words["PMT"][3], "Taxa de juros por período.");
        // English has the words of Desk.
        assert!(read("en").is_empty() && read("en_GB").is_empty());
    }
}

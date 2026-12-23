// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The drawings of the shape library that come from Fluent Emoji High
//! Contrast of Microsoft (D-052, D-127), and their names in the language
//! of the interface, from the Unicode CLDR. `data/shapes/make.py` writes
//! both, and a resource bundle holds them compressed.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, Once};

use gtk::gio;

use super::Categories;

const FOLDER: &str = "/br/com/brahm/Desk/shapes";

/// A drawing: its id, its categories and its path.
pub(super) type Drawing = (&'static str, Categories, &'static str);

/// The name of a drawing, and the other words that find it.
type Name = (&'static str, &'static str);
type Names = HashMap<&'static str, Name>;

/// A file of the bundle.
fn read(file: &str) -> Option<String> {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        gio::resources_register_include!("shapes.gresource")
            .expect("the build script makes a valid resource bundle");
    });
    let path = format!("{FOLDER}/{file}");
    let data = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
    String::from_utf8(data.to_vec()).ok()
}

/// The drawings, in the order of `categories.txt`.
pub(super) fn all() -> Vec<Drawing> {
    static TEXT: LazyLock<String> = LazyLock::new(|| read("outlines.txt").unwrap_or_default());
    TEXT.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (id, of, path) = (fields.next()?, fields.next()?, fields.next()?);
            Some((id, Categories::read(of), path))
        })
        .collect()
}

/// The name of a drawing in the language of the interface, or in English
/// when the names are not in it (B-282).
pub(super) fn name(id: &str) -> Name {
    // The names of a language are read once and kept while the app runs.
    static READ: Mutex<Vec<(&'static str, &'static Names)>> = Mutex::new(Vec::new());
    let language = crate::i18n::language();
    let mut read_names = READ.lock().unwrap_or_else(|e| e.into_inner());
    let known = read_names.iter().find(|(l, _)| *l == language);
    let names = known.map(|(_, names)| *names).unwrap_or_else(|| {
        let text = read(&format!("names/{language}.txt")).or_else(|| read("names/en.txt"));
        let text: &'static str = text.unwrap_or_default().leak();
        let names: &'static Names = Box::leak(Box::new(
            text.lines()
                .filter_map(|line| {
                    let mut fields = line.split('\t');
                    Some((fields.next()?, (fields.next()?, fields.next()?)))
                })
                .collect(),
        ));
        read_names.push((language, names));
        names
    });
    names.get(id).copied().unwrap_or_default()
}

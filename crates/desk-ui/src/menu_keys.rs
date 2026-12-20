// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The check of the access keys of menus in every language (GNM-09): two
//! items that GTK shows together have keys of their own, as they have in
//! English. The tests of `desk-ui` run it on the menus of the window, and
//! an app runs it on the menus of the window with what its area adds
//! (B-165 AC-10).

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{in_language, languages};

/// The key of a label: the letter after its underline, lower case, or
/// none.
pub fn key(label: &str) -> Option<char> {
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        if c == '_' {
            match chars.next() {
                Some('_') => continue,
                Some(k) => return k.to_lowercase().next(),
                None => return None,
            }
        }
    }
    None
}

/// The labels GTK shows together, for each level of a menu: a section
/// is part of the level it is in, and a submenu is a level of its own.
/// The field Go to Page, a widget of the menu, has the label `go_to`.
pub fn levels(model: &gio::MenuModel, go_to: &str) -> Vec<Vec<String>> {
    fn walk(model: &gio::MenuModel, level: usize, go_to: &str, out: &mut Vec<Vec<String>>) {
        for i in 0..model.n_items() {
            let custom = model
                .item_attribute_value(i, "custom", Some(glib::VariantTy::STRING))
                .and_then(|v| v.get::<String>());
            let label = model
                .item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
                .and_then(|v| v.get::<String>())
                .or_else(|| (custom.as_deref() == Some("go-to-page")).then(|| go_to.to_owned()));
            if let Some(label) = &label {
                out[level].push(label.clone());
            }
            if let Some(section) = model.item_link(i, "section") {
                walk(&section, level, go_to, out);
            }
            if let Some(submenu) = model.item_link(i, "submenu") {
                out.push(Vec::new());
                let at = out.len() - 1;
                walk(&submenu, at, go_to, out);
            }
        }
    }
    let mut out = vec![Vec::new()];
    walk(model, 0, go_to, &mut out);
    out
}

/// Two labels of one level whose keys are alike in a language and differ
/// in English.
pub fn shared(english: &[String], translated: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (i, (a, ta)) in english.iter().zip(translated).enumerate() {
        for (b, tb) in english.iter().zip(translated).skip(i + 1) {
            let (Some(ka), Some(kb)) = (key(ta), key(tb)) else {
                continue;
            };
            if ka == kb && key(a) != key(b) {
                found.push(format!("{ta:?} and {tb:?}"));
            }
        }
    }
    found
}

/// The pairs of labels of `menus`, a level at a time, whose access keys
/// are alike in a language and differ in English, each named with the
/// language and the menu. `menus` builds the menus, with the label of the
/// field Go to Page, in the language the thread runs in.
pub fn clashes(menus: &dyn Fn() -> Vec<(String, gio::MenuModel, String)>) -> Vec<String> {
    let read = || -> Vec<(String, Vec<Vec<String>>)> {
        menus()
            .into_iter()
            .map(|(name, menu, go_to)| {
                let levels = levels(&menu, &go_to);
                (name, levels)
            })
            .collect()
    };
    let english = in_language(None, read);
    let mut failures = Vec::new();
    for language in languages() {
        let translated = in_language(Some(language), read);
        for ((name, en), (_, tr_levels)) in english.iter().zip(&translated) {
            for (a, b) in en.iter().zip(tr_levels) {
                for pair in shared(a, b) {
                    failures.push(format!("{language}: {name}: {pair}"));
                }
            }
        }
    }
    failures.sort();
    failures.dedup();
    failures
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The access keys of the menus, dialogs and bars in every language
//! (GNM-09): two items that GTK shows together have keys of their own, as
//! they have in English. The menus are the ones the windows build, in
//! each of their states.

use std::sync::Arc;

use gtk::gio;

use desk_model::Field;

use super::*;
use crate::i18n::{in_language, languages, tr};

/// The key of a label: the letter after its underline, lower case, or
/// none.
fn key(label: &str) -> Option<char> {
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
fn levels(model: &gio::MenuModel) -> Vec<Vec<String>> {
    fn walk(model: &gio::MenuModel, level: usize, out: &mut Vec<Vec<String>>) {
        for i in 0..model.n_items() {
            let label = model
                .item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
                .and_then(|v| v.get::<String>());
            if let Some(label) = &label {
                out[level].push(label.clone());
            }
            if let Some(section) = model.item_link(i, "section") {
                walk(&section, level, out);
            }
            if let Some(submenu) = model.item_link(i, "submenu") {
                out.push(Vec::new());
                let at = out.len() - 1;
                walk(&submenu, at, out);
            }
        }
    }
    let mut out = vec![Vec::new()];
    walk(model, 0, &mut out);
    out
}

const WRITER: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Writer",
    name: "Desk Writer",
    version: "0",
};

const SLIDES: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Slides",
    name: "Desk Slides",
    version: "0",
};

const TABLES: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Tables",
    name: "Desk Tables",
    version: "0",
};

/// The context menu of text with its sections filled as one state of the
/// text at the cursor fills them.
fn context(slides: bool, hyphenate: Option<bool>, field: Option<&Field>) -> gio::Menu {
    let menu = context_menu(slides);
    // A misspelled word with a guess.
    menu.guesses.append(Some("guess"), Some("win.none"));
    menu.guesses
        .append(Some(&tr("_Ignore Spelling")), Some("win.ignore-spelling"));
    menu.guesses
        .append(Some(&tr("_Learn Spelling")), Some("win.learn-spelling"));
    match hyphenate {
        Some(true) => menu
            .hyphenation
            .append(Some(&tr("Never _Hyphenate")), Some("win.never-hyphenate")),
        Some(false) => menu.hyphenation.append(
            Some(&tr("Allow _Hyphenation")),
            Some("win.allow-hyphenation"),
        ),
        None => {}
    }
    if let Some(field) = field {
        field_items(
            &menu.field,
            field,
            &desk_model::table::Locale::en_us(),
            &|_, _| {},
        );
    }
    fill_undo(&menu.undo, None);
    menu.menu
}

/// Every menu of the windows, named for the message of a failure, in the
/// language the thread runs in.
fn menus() -> Vec<(String, gio::MenuModel)> {
    let mut out: Vec<(String, gio::MenuModel)> = Vec::new();
    let mut add = |name: &str, menu: gio::Menu| out.push((name.to_owned(), menu.upcast()));
    for slides in [false, true] {
        let app = if slides { "Slides" } else { "Writer" };
        // The previous and the next place, for each kind of place: a menu
        // of its own for each, as the levels are read after.
        let kinds: Vec<_> = if slides {
            vec![crate::editing::Navigate::Page]
        } else {
            crate::editing::Navigate::ALL.to_vec()
        };
        for kind in kinds {
            let steps = gio::Menu::new();
            crate::document_controls::fill_steps(&steps, slides, kind);
            let navigation = crate::document_controls::navigation_menu(slides, &steps);
            let view = if slides {
                slides::view_menu(&navigation)
            } else {
                header::view_menu(&navigation)
            };
            let info = if slides { SLIDES } else { WRITER };
            for opens in [false, true] {
                add(
                    &format!("{app} main menu ({kind:?})"),
                    header::main_menu(info, opens, &view),
                );
                add(
                    &format!("{app} more commands"),
                    header::more_commands(opens),
                );
            }
        }
        for objects in [false, true] {
            add(
                &format!("{app} Insert"),
                if slides {
                    slides::insert_menu(objects)
                } else {
                    header::insert_menu(objects)
                },
            );
        }
        add(
            &format!("{app} zoom"),
            crate::document_controls::zoom_menu(slides),
        );
        let fields = [
            None,
            Some(Field::PageNumber {
                format: Default::default(),
            }),
            Some(Field::DateTime {
                pattern: Arc::from("yyyy-MM-dd"),
                shown: Arc::from(""),
                update: true,
            }),
            Some(Field::FileName {
                shown: Arc::from(""),
                path: true,
                extension: true,
            }),
            Some(Field::Merge {
                name: Arc::from("Work Address"),
                sender: true,
                single_line: false,
                shown: None,
                origin: None,
            }),
        ];
        for hyphenate in [None, Some(true), Some(false)] {
            for field in &fields {
                add(
                    &format!("{app} context menu ({hyphenate:?}, {field:?})"),
                    context(slides, hyphenate, field.as_ref()),
                );
            }
        }
    }
    add("Slides Add Slide", slides::add_slide_menu());
    add("Slides Play", slides::play_menu());
    add("Slides slide", slides::slide_menu());
    add("Slides thumbnails", crate::thumbnails::thumbnails_menu());
    add("Arrange", objects::arrange_menu());
    add("Shapes", header::shape_menu());
    add("Change Markup", header::markup_menu());
    add("Chart", tables::chart_menu());
    add("Add Page", add_page_menu());
    add("Format", format_menu());
    add("Edit", edit_menu());
    add("count", crate::document_controls::count_menu());
    add("review bar", crate::review_bar::actions_menu());
    add("mail merge Insert", crate::mail_merge::insert_menu());
    add(
        "mail merge source",
        crate::mail_merge::source_menu(&["Family".to_owned()]),
    );
    add("styles", crate::styles_drawer::style_menu());
    add("object styles", crate::object_styles_pane::commands_menu());
    add("line spacing", crate::format_pane::line_spacing_menu());
    add("lists", crate::format_pane::list_menu());
    add(
        "Format pane",
        crate::format_pane::format_menu(&gio::Menu::new()),
    );
    add("object", crate::format_pane::object_menu());
    use crate::tables::{bars, header as sheet};
    add("Tables main menu", sheet::main_menu(TABLES));
    add("Tables more commands", sheet::more_commands());
    add("Tables View", sheet::view_menu());
    add("Tables zoom", sheet::zoom_menu());
    for objects in [false, true] {
        add("Tables Insert", sheet::insert_menu(objects));
    }
    add("Tables Add Sheet", sheet::add_sheet_menu());
    add("Tables add item", sheet::add_item_menu());
    add("Tables sheet", sheet::sheet_menu());
    add("Tables item", sheet::item_menu());
    let history = gio::Menu::new();
    sheet::fill_history(&history, Some("Typing"), Some("Typing"));
    add("Tables table", sheet::table_menu(&history));
    add("Tables data format", bars::data_format_menu());
    add("Tables more", bars::more_menu());
    add("Tables functions", bars::function_menu());
    out
}

/// The labels with an access key that one function of the source shows
/// together, other than in menus, which [`menus`] builds: the buttons and
/// rows of a dialog, a bar or a pane. As English messages, by function.
fn by_function() -> Vec<(String, Vec<String>)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = vec![root];
    let mut out = Vec::new();
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            for entry in std::fs::read_dir(&path).unwrap() {
                paths.push(entry.unwrap().path());
            }
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        // The tests are not shown.
        let text = text
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or_default();
        for (name, body) in functions(text) {
            // Menus are built by [`menus`], level by level.
            if name.contains("menu") || MENU_PARTS.contains(&name.as_str()) {
                continue;
            }
            let mut labels: Vec<String> = messages(body)
                .into_iter()
                .filter(|m| key(m).is_some())
                .collect();
            labels.sort();
            labels.dedup();
            if labels.len() > 1 {
                out.push((format!("{}: {name}", path.display()), labels));
            }
        }
    }
    out
}

/// Functions that fill menus without "menu" in their names.
const MENU_PARTS: &[&str] = &[
    "fill_undo",
    "fill_guesses",
    "fill_hyphenation",
    "field_items",
    "fill_steps",
    "step_labels",
    "fill_history",
    "contact_items",
    "more_commands",
];

/// The functions of a text, by name, each with its body up to the next
/// function.
fn functions(text: &str) -> Vec<(String, &str)> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let rest = trimmed
            .strip_prefix("pub(crate) ")
            .or_else(|| trimmed.strip_prefix("pub(super) "))
            .or_else(|| trimmed.strip_prefix("pub "))
            .unwrap_or(trimmed);
        let rest = ["const ", "async ", "unsafe "]
            .iter()
            .fold(rest, |r, p| r.strip_prefix(p).unwrap_or(r));
        if let Some(rest) = rest.strip_prefix("fn ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            starts.push((at, name));
        }
        at += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(i, (from, name))| {
            let to = starts.get(i + 1).map_or(text.len(), |(t, _)| *t);
            (name.clone(), &text[*from..to])
        })
        .collect()
}

/// The messages a text translates with `tr("...")`, written in full.
fn messages(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("tr(\"") {
        let before = rest[..at].chars().next_back();
        rest = &rest[at + 4..];
        // `tr(`, not `ctr(` or `trc(`.
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let Some(end) = rest.find("\")") else { break };
        let message = &rest[..end];
        if !message.contains('\\') && !message.contains('"') {
            out.push(message.to_owned());
        }
    }
    out
}

/// Two labels of one level whose keys are alike in a language and differ
/// in English.
fn shared(english: &[String], translated: &[String]) -> Vec<String> {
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

#[test]
fn gnm_09_keys_are_read_from_labels() {
    assert_eq!(key("_Save"), Some('s'));
    assert_eq!(key("Save _As…"), Some('a'));
    assert_eq!(key("저장(_S)"), Some('s'));
    assert_eq!(key("a__b _C"), Some('c'));
    assert_eq!(key("None"), None);
}

#[test]
fn gnm_09_dialogs_are_found_in_the_source() {
    let found = by_function();
    let has = |labels: &[&str]| {
        found
            .iter()
            .any(|(_, f)| labels.iter().all(|l| f.contains(&(*l).to_owned())))
    };
    // The buttons of Save Changes?, the find bar and the drawing bar.
    assert!(has(&["_Discard", "_Save", "_Cancel"]), "{found:?}");
    assert!(has(&["Replace _All", "_Replace", "Replace & _Find"]));
    assert!(has(&["_Pen", "C_rayon"]));
}

/// A text as a string of JSON.
fn json(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn gnm_09_items_shown_together_have_keys_of_their_own() {
    // Open Recent reads the recent files of GTK, which needs a display.
    if crate::with_gtk(items_have_keys_of_their_own).is_none() {
        eprintln!("no display: the access keys of the menus are not checked");
    }
}

#[test]
fn gnm_09_labels_of_dialogs_and_panes_have_keys_of_their_own() {
    let mut failures = Vec::new();
    for language in languages() {
        for (place, group) in &by_function() {
            let translated: Vec<String> =
                in_language(Some(language), || group.iter().map(|m| tr(m)).collect());
            for pair in shared(group, &translated) {
                failures.push(format!("{language}: {place}: {pair}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} keys shared:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn items_have_keys_of_their_own() {
    let english: Vec<(String, Vec<Vec<String>>)> = in_language(None, || {
        menus()
            .into_iter()
            .map(|(name, menu)| (name, levels(&menu)))
            .collect()
    });
    let functions = by_function();
    // For the scripts that place keys: the labels shown together, as
    // JSON, a list of lists of English labels.
    if let Ok(path) = std::env::var("DESK_ACCESS_KEYS") {
        let groups: Vec<String> = english
            .iter()
            .flat_map(|(_, levels)| levels)
            .chain(functions.iter().map(|(_, f)| f))
            .map(|g| {
                let labels: Vec<String> = g.iter().map(|l| json(l)).collect();
                format!("[{}]", labels.join(", "))
            })
            .collect();
        std::fs::write(path, format!("[{}]", groups.join(",\n"))).unwrap();
    }
    let mut failures = Vec::new();
    for language in languages() {
        let translated: Vec<Vec<Vec<String>>> = in_language(Some(language), || {
            menus().iter().map(|(_, menu)| levels(menu)).collect()
        });
        for ((name, en), tr_levels) in english.iter().zip(&translated) {
            for (a, b) in en.iter().zip(tr_levels) {
                for pair in shared(a, b) {
                    failures.push(format!("{language}: {name}: {pair}"));
                }
            }
        }
    }
    failures.sort();
    failures.dedup();
    assert!(
        failures.is_empty(),
        "{} keys shared:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

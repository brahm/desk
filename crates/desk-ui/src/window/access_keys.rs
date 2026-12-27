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
use crate::menu_keys::{key, levels, shared};

/// The kinds of document Desk Writer opens, for its Open Recent.
const WRITER_OPENS: header::Filters = &[("Word Documents", &["docx"])];

/// A profile as that of Desk Writer, whose main menu has Help.
const WRITER: Profile = Profile {
    guide: true,
    ..crate::profile::tests::profile("Desk Writer", crate::ContainerKind::Pages)
};

const SLIDES: Profile = crate::profile::tests::profile("Desk Slides", crate::ContainerKind::Slides);

/// The context menu of text with its sections filled as one state of the
/// text at the cursor fills them.
fn context(profile: &Profile, hyphenate: Option<bool>, field: Option<&Field>) -> gio::Menu {
    // With the items of a link in one of the states.
    let menu = context_menu(profile, &gio::Menu::new(), hyphenate == Some(true));
    // A misspelled word with a guess.
    menu.guesses.append_item(&commands::item("win.none"));
    for item in spelling_items() {
        menu.guesses.append_item(&item);
    }
    if let Some(never) = hyphenate {
        menu.hyphenation
            .append_item(&hyphenation_item(never, "word"));
    }
    if let Some(field) = field {
        field_items(
            &menu.field,
            field,
            &desk_model::table::Locale::en_us(),
            &|_, _| {},
        );
    }
    menu.change
        .append_item(&commands::item("win.accept-change"));
    menu.change
        .append_item(&commands::item("win.reject-change"));
    menu.menu
}

/// The label of the field Go to Page in the menus of an app, by the
/// name of the menu.
fn go_to(menu: &str) -> String {
    if menu.starts_with("Slides") {
        tr("_Go to Slide")
    } else {
        tr("_Go to Page")
    }
}

/// Every menu of the windows, named for the message of a failure, in the
/// language the thread runs in.
fn menus() -> Vec<(String, gio::MenuModel)> {
    let mut out: Vec<(String, gio::MenuModel)> = Vec::new();
    let mut add = |name: &str, menu: gio::Menu| out.push((name.to_owned(), menu.upcast()));
    for slides in [false, true] {
        let app = if slides { "Slides" } else { "Writer" };
        let profile = if slides { &SLIDES } else { &WRITER };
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
            for opens in [None, Some(WRITER_OPENS)] {
                add(
                    &format!("{app} main menu ({kind:?})"),
                    header::main_menu(profile, opens, &view),
                );
            }
        }
        for (objects, adds) in [(false, false), (true, false), (true, true)] {
            add(
                &format!("{app} Insert"),
                if slides {
                    slides::insert_menu(objects, adds)
                } else {
                    header::insert_menu(objects, adds)
                },
            );
        }
        add(
            &format!("{app} zoom"),
            crate::document_controls::zoom_menu(profile.container),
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
                    context(profile, hyphenate, field.as_ref()),
                );
            }
        }
        // The menus of the other kinds of selection, with every section.
        let every = crate::commands::State {
            shapes: 1,
            images: 1,
            media: 1,
            equations: 1,
            text_box: true,
            thread: true,
            ..Default::default()
        };
        // A chart alone, and one that shows what its menu can hide.
        let alone = crate::commands::State {
            charts: 1,
            ..Default::default()
        };
        let mut chart = desk_model::Chart::new(desk_model::chart::ChartKind::Column);
        (chart.title, chart.legend) = (Some(String::new()), true);
        crate::chart_pane::chart_tab::show_border(&mut chart, true);
        let kinds: [(&str, &dyn Fn() -> gio::Menu); 5] = [
            ("cells", &|| cells_menu(profile)),
            ("objects", &|| objects_menu(profile, &every, None)),
            ("a chart", &|| objects_menu(profile, &alone, None)),
            ("a full chart", &|| {
                objects_menu(profile, &alone, Some(&chart))
            }),
            ("page", &|| page_menu(profile)),
        ];
        for (kind, menu) in kinds {
            add(&format!("{app} context menu of {kind}"), menu());
        }
        for bar in [BarMenu::Column, BarMenu::Row, BarMenu::Table] {
            for (header, of) in [(false, "a table"), (true, "the headers of a table")] {
                add(
                    &format!("{app} {bar:?} of {of}"),
                    bar_menu(profile, bar, "Total", header),
                );
            }
        }
    }
    add("Slides Add Slide", slides::add_slide_menu());
    add("Slides Play", slides::play_menu());
    add("Slides slide", slides::slide_menu());
    add("Page thumbnails", crate::thumbnails::thumbnails_menu(false));
    add(
        "Slides thumbnails",
        crate::thumbnails::thumbnails_menu(true),
    );
    add("Arrange", objects::arrange_menu());
    add("Shapes", header::shape_menu());
    add("Formula", header::formula_menu());
    add("Change Markup", header::markup_menu());
    add("Chart", crate::chart_types::menu());
    add("Add Page", header::add_page_menu(false));
    add("Format", format_menu());
    add("count", crate::document_controls::count_menu());
    add("review bar", crate::review_bar::actions_menu());
    add("mail merge Insert", crate::mail_merge::insert_menu());
    add(
        "mail merge source",
        crate::mail_merge::source_menu(&["Family".to_owned()]),
    );
    add("styles", crate::styles_drawer::style_menu());
    add("new style", crate::styles_drawer::new_menu());
    add("styles popover", crate::styles_drawer::popover_menu());
    add("object styles", crate::object_styles_pane::commands_menu());
    add("table styles", crate::table_styles::commands_menu());
    add("chart styles", crate::chart_styles::commands_menu());
    add("line spacing", crate::format_pane::line_spacing_menu());
    add("lists", crate::format_pane::list_menu());
    add(
        "Format pane",
        crate::format_pane::format_menu(&gio::Menu::new()),
    );
    add("object", crate::format_pane::object_menu());
    out
}

/// The labels with an access key that one function of the source shows
/// together, other than in menus, which [`menus`] builds: the buttons and
/// rows of a dialog, a bar or a pane. As English messages, by function.
fn by_function() -> Vec<(String, Vec<String>)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    // The bars and panes of the area of Desk Tables too (B-165 AC-2).
    let tables = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../desk-tables/src");
    let mut paths = vec![root, tables];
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
            if MENU_PARTS.contains(&name.as_str()) {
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

/// The functions that build menus, which [`menus`] reads level by level,
/// and those of the command search alone, which shows no keys.
const MENU_PARTS: &[&str] = &[
    "context_menu",
    "fill_undo",
    "fill_change",
    "cells_menu",
    "bar_menu",
    "objects_menu",
    "page_menu",
    "placing_menu",
    "mask_menu",
    "fill_guesses",
    "fill_correction",
    "fill_hyphenation",
    "spelling_items",
    "hyphenation_item",
    "field_items",
    "fill_steps",
    "step_labels",
    "navigate_label",
    "fill_history",
    "contact_items",
    "more_commands",
    "main_menu",
    "recent_menu",
    "markup_menu",
    "view_menu",
    "insert_menu",
    "shape_menu",
    "zoom_menu",
    "navigation_menu",
    "count_menu",
    "add_slide_menu",
    "play_menu",
    "slide_menu",
    "arrange_menu",
    "chart_menu",
    "add_page_menu",
    "format_menu",
    "edit_menu",
    "substitutions_menu",
    "transformations_menu",
    "spacing_menu",
    "baseline_menu",
    "spelling_menu",
    "writing_tools_menu",
    "actions_menu",
    "source_menu",
    "style_menu",
    "commands_menu",
    "line_spacing_menu",
    "list_menu",
    "object_menu",
    "add_sheet_menu",
    "add_item_menu",
    "sheet_menu",
    "item_menu",
    "table_menu",
    "data_format_menu",
    "more_menu",
    "formula_menu",
    "thumbnails_menu",
    "menu_label",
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
    assert!(has(&["Replace _All", "_Replace", "Replace and _Find"]));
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
        // CI runs the tests on a display of their own.
        assert!(std::env::var_os("CI").is_none(), "no display in CI");
        eprintln!("no display: the access keys of the menus are not checked");
    }
}

#[test]
fn gnm_09_labels_of_dialogs_and_panes_have_keys_of_their_own() {
    let functions = by_function();
    let mut failures = Vec::new();
    for language in languages() {
        for (place, group) in &functions {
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
            .map(|(name, menu)| {
                let levels = levels(&menu, &go_to(&name));
                (name, levels)
            })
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
            menus()
                .iter()
                .map(|(name, menu)| levels(menu, &go_to(name)))
                .collect()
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

#[test]
fn b168_ac3_every_action_of_the_menus_is_in_the_register() {
    let missing = crate::with_gtk(|| {
        let mut missing = Vec::new();
        // The menus Search Commands alone reads, which show no keys.
        let search: [(String, gio::MenuModel); 2] = [
            ("Edit".to_owned(), edit_menu().upcast()),
            ("more".to_owned(), header::more_commands(true).upcast()),
        ];
        for (name, menu) in menus().into_iter().chain(search) {
            let profile = if name.starts_with("Slides") {
                &SLIDES
            } else {
                &WRITER
            };
            for action in crate::commands::unregistered(profile, &menu) {
                missing.push(format!("{name}: {action}"));
            }
        }
        missing
    });
    let Some(mut missing) = missing else {
        assert!(std::env::var_os("CI").is_none(), "no display in CI");
        return;
    };
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "not in the register:\n{}",
        missing.join("\n")
    );
}

#[test]
fn b245_no_menu_has_two_submenus_of_one_label() {
    // A popover names each submenu by its label, so the second of two
    // submenus called alike opens the first (B-245).
    fn submenus(model: &gio::MenuModel, out: &mut Vec<String>) {
        for i in 0..model.n_items() {
            if let Some(section) = model.item_link(i, "section") {
                submenus(&section, out);
            }
            if let Some(submenu) = model.item_link(i, "submenu") {
                if let Some(label) = model
                    .item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
                    .and_then(|v| v.get::<String>())
                {
                    out.push(label);
                }
                submenus(&submenu, out);
            }
        }
    }
    let twice = crate::with_gtk(|| {
        let mut twice = Vec::new();
        for (name, menu) in menus() {
            let mut labels = Vec::new();
            submenus(&menu, &mut labels);
            labels.sort();
            for pair in labels.windows(2).filter(|p| p[0] == p[1]) {
                twice.push(format!("{name}: {}", pair[0]));
            }
        }
        twice
    });
    let Some(mut twice) = twice else {
        assert!(std::env::var_os("CI").is_none(), "no display in CI");
        return;
    };
    twice.dedup();
    assert!(
        twice.is_empty(),
        "two submenus of one label:\n{}",
        twice.join("\n")
    );
}

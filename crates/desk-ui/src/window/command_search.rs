// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Search Commands (GNM-10): the commands of the register, found by name,
//! as the search of the Help menu of iWork found the items of the menu
//! bar (B-168 AC-7). Ctrl+/ and the main menu open it.

use adw::prelude::*;
use gtk::{gio, glib};

use crate::i18n::tr;
use crate::profile::Profile;

/// A command that the search can find.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Command {
    /// Its name, without the underline of the mnemonic.
    pub name: String,
    /// Where it is, as "Insert › Break".
    pub path: String,
    /// The action, with its prefix: "win.insert-page-break".
    pub action: String,
    pub target: Option<glib::Variant>,
    /// The other names it is found by: the label of its menu, and the
    /// name iWork gives it.
    pub also: String,
}

/// The name of a menu item without the underline of its mnemonic; a
/// doubled underline stands for one.
pub(super) fn plain(label: &str) -> String {
    crate::i18n::without_mnemonic(label)
}

/// The command of `profile` that an item runs, named by the register: by
/// its name when it has one, else by the label of the item; and found by
/// its label and by the name iWork gives it too.
fn named(
    profile: &Profile,
    label: String,
    path: &str,
    action: String,
    target: Option<glib::Variant>,
) -> Command {
    let entry = profile.command_of(&action, target.as_ref());
    let iwork = entry.and_then(|c| c.iwork).map(tr).unwrap_or_default();
    let (name, also) = match entry.filter(|c| !c.name.is_empty()) {
        Some(c) => (tr(c.name), format!("{label} {iwork}")),
        None => (label, iwork),
    };
    Command {
        name,
        path: path.to_owned(),
        action,
        target,
        also,
    }
}

/// The commands of `menu`, under the menus of `path`, in their order.
pub(super) fn commands(
    profile: &Profile,
    menu: &gio::MenuModel,
    path: &str,
    out: &mut Vec<Command>,
) {
    for i in 0..menu.n_items() {
        let label = menu
            .item_attribute_value(i, "label", Some(glib::VariantTy::STRING))
            .and_then(|v| v.get::<String>())
            .map(|l| plain(&l));
        if let Some(action) = menu
            .item_attribute_value(i, "action", Some(glib::VariantTy::STRING))
            .and_then(|v| v.get::<String>())
            && let Some(label) = label.clone()
        {
            let target = menu.item_attribute_value(i, "target", None);
            let known = out.iter().any(|c| c.action == action && c.target == target);
            if !known && profile.offers(&action, target.as_ref()) {
                out.push(named(profile, label, path, action, target));
            }
        }
        if let Some(section) = menu.item_link(i, "section") {
            commands(profile, &section, path, out);
        }
        if let Some(submenu) = menu.item_link(i, "submenu") {
            let name = label.unwrap_or_default();
            let inner = if path.is_empty() {
                name
            } else {
                format!("{path} › {name}")
            };
            commands(profile, &submenu, &inner, out);
        }
    }
}

/// The commands of `profile` with a key that no menu holds, such as Bold
/// or Find Next, under the section of the Keyboard Shortcuts dialog they
/// are in. A key a widget handles runs no action, and is not a command.
pub(super) fn keyed(profile: &Profile, out: &mut Vec<Command>) {
    for command in profile.commands() {
        let Some((action, target)) = command
            .action
            .filter(|_| !command.keys.is_empty())
            .and_then(|a| gio::Action::parse_detailed_name(a).ok())
        else {
            continue;
        };
        let action = action.to_string();
        if out.iter().any(|c| c.action == action && c.target == target) {
            continue;
        }
        out.push(Command {
            name: command.title(),
            path: tr(crate::shortcuts::title(command.section, profile)),
            action,
            target,
            also: command.iwork.map(tr).unwrap_or_default(),
        });
    }
}

/// Folds a text for matching: lower case, without accents, so that
/// "pagina" finds "Página".
pub(super) fn fold(text: &str) -> String {
    glib::normalize(text.to_lowercase(), glib::NormalizeMode::All)
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect()
}

/// Whether `command` matches every word of `query`, in any order: each
/// starts a word of its names or of its menus, so that "row" finds Add
/// Row Above and not Arrow.
pub(super) fn matches(command: &Command, query: &str) -> bool {
    let haystack = fold(&format!(
        "{} {} {}",
        command.name, command.path, command.also
    ));
    let words: Vec<&str> = haystack
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .all(|word| words.iter().any(|w| w.starts_with(word)))
}

/// Whether the window or the app has the action, and whether it can run
/// it now; None when it has no such action.
fn state(
    window: &adw::ApplicationWindow,
    actions: &gio::ActionGroup,
    action: &str,
) -> Option<bool> {
    if let Some(name) = action.strip_prefix("win.") {
        actions
            .has_action(name)
            .then(|| actions.is_action_enabled(name))
    } else if let Some(name) = action.strip_prefix("app.") {
        window
            .application()
            .and_then(|app| app.lookup_action(name))
            .map(|a| a.is_enabled())
    } else {
        // The actions of the window of GTK, such as Close Window. The
        // actions of a pane, such as those of the styles, run in it.
        action.starts_with("window.").then_some(true)
    }
}

/// The row of a command: its name, where it is and its key; dimmed when
/// it is off. Names are text, not markup, as Find & Replace.
fn row(command: &Command, on: bool, accel: Option<&str>) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(&command.name)
        .subtitle(&command.path)
        .use_markup(false)
        .activatable(on)
        .sensitive(on)
        .build();
    if let Some(accel) = accel {
        let label = adw::ShortcutLabel::new(accel);
        label.set_valign(gtk::Align::Center);
        row.add_suffix(&label);
    }
    row
}

/// Shows the search over `window`, with the commands of `menus`, each a
/// menu and the name of where it is, then those of `profile` with a key.
/// `actions` are those of the document in sight, the `win.` group of the
/// window. A command that cannot run now shows dimmed, after those that
/// can, and does not run (B-168 AC-8, D-072).
pub(crate) fn present(
    window: &adw::ApplicationWindow,
    actions: &gio::ActionGroup,
    profile: &Profile,
    menus: &[(String, gio::MenuModel)],
) {
    let mut found = Vec::new();
    for (path, menu) in menus {
        commands(profile, menu, path, &mut found);
    }
    keyed(profile, &mut found);
    let mut found: Vec<(Command, bool)> = found
        .into_iter()
        .filter_map(|c| state(window, actions, &c.action).map(|on| (c, on)))
        .collect();
    // Those that can run first, each part in its order.
    found.sort_by_key(|(_, on)| !on);
    let app = window.application();

    let dialog = adw::Dialog::builder()
        .title(tr("Search Commands"))
        .content_width(460)
        .content_height(380)
        .build();
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(tr("Search commands…"))
        .hexpand(true)
        .build();
    let header = adw::HeaderBar::builder().title_widget(&entry).build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["navigation-sidebar"])
        .build();
    list.update_property(&[gtk::accessible::Property::Label(&tr("Commands"))]);
    let mut rows = Vec::new();
    for (command, on) in found {
        let detailed = gio::Action::print_detailed_name(&command.action, command.target.as_ref());
        let accel = app
            .as_ref()
            .and_then(|app| app.accels_for_action(&detailed).first().cloned());
        let row = row(&command, on, accel.as_deref());
        list.append(&row);
        rows.push((row, command));
    }
    let rows = std::rc::Rc::new(rows);
    let empty = adw::StatusPage::builder()
        .icon_name("edit-find-symbolic")
        .title(tr("No Commands Found"))
        .css_classes(["compact"])
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    let stack = gtk::Stack::new();
    stack.add_named(&scrolled, Some("list"));
    stack.add_named(&empty, Some("empty"));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));
    dialog.set_child(Some(&view));

    // Runs a command once the dialog has gone, so that what it opens
    // shows over the window.
    let run = {
        let dialog = dialog.downgrade();
        let window = window.downgrade();
        move |row: &adw::ActionRow, command: &Command| {
            let (Some(dialog), Some(window)) = (dialog.upgrade(), window.upgrade()) else {
                return;
            };
            // A command that is off does not run (D-072).
            if !row.is_sensitive() {
                return;
            }
            dialog.close();
            let command = command.clone();
            glib::idle_add_local_once(move || {
                let _ =
                    WidgetExt::activate_action(&window, &command.action, command.target.as_ref());
            });
        }
    };
    {
        let rows = rows.clone();
        let run = run.clone();
        list.connect_row_activated(move |_, row| {
            if let Some((row, command)) = rows
                .iter()
                .find(|(r, _)| r.upcast_ref::<gtk::ListBoxRow>() == row)
            {
                run(row, command);
            }
        });
    }
    // A row found that can run.
    let runs = |row: &adw::ActionRow| row.is_visible() && row.is_sensitive();
    let first_shown = {
        let rows = rows.clone();
        move || rows.iter().find(|(row, _)| runs(row)).cloned()
    };
    {
        let list = list.clone();
        let stack = stack.clone();
        let rows = rows.clone();
        let first_shown = first_shown.clone();
        entry.connect_search_changed(move |entry| {
            let query = entry.text();
            for (row, command) in rows.iter() {
                row.set_visible(matches(command, &query));
            }
            list.select_row(first_shown().map(|(row, _)| row).as_ref());
            let any = rows.iter().any(|(row, _)| row.is_visible());
            stack.set_visible_child_name(if any { "list" } else { "empty" });
        });
    }
    {
        let list = list.clone();
        let first_shown = first_shown.clone();
        let run = run.clone();
        let rows = rows.clone();
        entry.connect_activate(move |_| {
            let selected = list.selected_row().and_then(|selected| {
                rows.iter()
                    .find(|(r, _)| r.upcast_ref::<gtk::ListBoxRow>() == &selected && runs(r))
                    .cloned()
            });
            if let Some((row, command)) = selected.or_else(&first_shown) {
                run(&row, &command);
            }
        });
    }
    {
        // The arrows move through the list while the keyboard stays in
        // the field.
        let list = list.clone();
        let rows = rows.clone();
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            let step: i32 = match key {
                gtk::gdk::Key::Down => 1,
                gtk::gdk::Key::Up => -1,
                _ => return glib::Propagation::Proceed,
            };
            let shown: Vec<_> = rows
                .iter()
                .filter(|(r, _)| runs(r))
                .map(|(r, _)| r.clone())
                .collect();
            if shown.is_empty() {
                return glib::Propagation::Stop;
            }
            let at = list.selected_row().and_then(|selected| {
                shown
                    .iter()
                    .position(|r| r.upcast_ref::<gtk::ListBoxRow>() == &selected)
            });
            let next = match at {
                Some(at) => (at as i32 + step).clamp(0, shown.len() as i32 - 1) as usize,
                None => 0,
            };
            list.select_row(Some(&shown[next]));
            shown[next].grab_focus();
            glib::Propagation::Stop
        });
        entry.add_controller(keys);
    }
    {
        // Escape in the field closes the search, as it would the dialog.
        let dialog = dialog.downgrade();
        entry.connect_stop_search(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        });
    }
    if let Some((row, _)) = first_shown() {
        list.select_row(Some(&row));
    }
    dialog.present(Some(window));
    entry.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(name: &str, path: &str) -> Command {
        Command {
            name: name.to_owned(),
            path: path.to_owned(),
            action: "win.x".to_owned(),
            target: None,
            also: String::new(),
        }
    }

    #[test]
    fn b168_ac7_a_name_shows_as_it_is_written() {
        crate::with_gtk(|| {
            let row = row(&command("Find & Replace", "Panes"), true, None);
            assert!(!row.uses_markup());
        });
    }

    #[test]
    fn gnm_10_menu_names_lose_the_mnemonic() {
        assert_eq!(plain("Page _Thumbnails"), "Page Thumbnails");
        assert_eq!(plain("Save _As…"), "Save As…");
        assert_eq!(plain("A__B"), "A_B");
        // Hindi writes the key of English in brackets after the label.
        assert_eq!(plain("सहेजें (_S)"), "सहेजें");
        assert_eq!(plain("प्रिंट करें (_P)…"), "प्रिंट करें…");
        assert_eq!(plain("Note (a)"), "Note (a)");
        // Korean writes it right after the word.
        assert_eq!(plain("다른 이름으로 저장(_A)…"), "다른 이름으로 저장…");
        // A doubled underline in brackets is text, not a key.
        assert_eq!(plain("x(__)"), "x(_)");
    }

    #[test]
    fn gnm_10_the_search_matches_every_word_without_accents() {
        let page = command("Quebra de página", "Inserir › Quebra");
        assert!(matches(&page, "pagina"));
        assert!(matches(&page, "QUEBRA ins"));
        assert!(matches(&page, ""));
        assert!(!matches(&page, "coluna"));
        // A word is found at its start (B-168 AC-7, tables/86-commands).
        let arrow = command("Arrow", "Arrange › Mask with Shape");
        assert!(matches(&arrow, "arr"));
        assert!(!matches(&arrow, "row"));
    }

    #[test]
    fn gnm_10_commands_come_from_sections_and_submenus_once() {
        let menu = gio::Menu::new();
        let section = gio::Menu::new();
        section.append(Some("_Ruler"), Some("win.ruler"));
        menu.append_section(None, &section);
        let breaks = gio::Menu::new();
        breaks.append(Some("_Page Break"), Some("win.insert-page-break"));
        breaks.append(Some("Again"), Some("win.ruler"));
        menu.append_submenu(Some("_Break"), &breaks);
        let mut found = Vec::new();
        let profile = crate::profile::tests::profile("Test", crate::ContainerKind::Pages);
        commands(&profile, menu.upcast_ref(), "Insert", &mut found);
        let names: Vec<_> = found
            .iter()
            .map(|c| (c.name.as_str(), c.path.as_str()))
            .collect();
        // A command with a name in the register goes by it (B-168 AC-7).
        assert_eq!(
            names,
            [
                ("Show ruler", "Insert"),
                ("Insert page break", "Insert › Break")
            ]
        );
        assert!(matches(&found[0], "ruler"));
    }

    #[test]
    fn b168_ac7_the_search_finds_by_the_name_of_iwork_in_any_order() {
        let menu = gio::Menu::new();
        menu.append(Some("_Preferences"), Some("app.preferences"));
        menu.append(Some("_Page Break"), Some("win.insert-page-break"));
        let mut found = Vec::new();
        let profile = crate::profile::tests::profile("Test", crate::ContainerKind::Pages);
        commands(&profile, menu.upcast_ref(), "Main Menu", &mut found);
        // Settings of Pages 16.0 is Preferences in GNOME.
        assert!(matches(&found[0], "settings"));
        assert!(matches(&found[1], "break page"));
        assert!(!matches(&found[1], "settings"));
    }

    #[test]
    fn b152_a_presentation_lists_no_command_of_a_document_of_text() {
        // KS-0276: the menus the apps share hold commands of Desk Writer.
        let listed = |container| {
            let profile = crate::profile::tests::profile("Test", container);
            let mut found = Vec::new();
            for menu in [
                crate::window::edit_menu().upcast::<gio::MenuModel>(),
                crate::window::arrange_menu().upcast(),
                crate::format_pane::object_menu().upcast(),
            ] {
                commands(&profile, &menu, "Menu", &mut found);
            }
            keyed(&profile, &mut found);
            found.into_iter().map(|c| c.action).collect::<Vec<_>>()
        };
        let (writer, slides) = (
            listed(crate::ContainerKind::Pages),
            listed(crate::ContainerKind::Slides),
        );
        for action in [
            "win.object-wrap",
            "win.move-to-master",
            "win.move-to-page",
            "win.masters-selectable",
            "win.save-final",
            "win.invisibles",
            "win.screen-view",
        ] {
            assert!(writer.iter().any(|a| a == action), "{action}");
            assert!(!slides.iter().any(|a| a == action), "{action}");
        }
        assert!(slides.iter().any(|a| a == "win.align-objects"));
    }

    #[test]
    fn b168_ac7_the_search_lists_the_commands_with_a_key_that_no_menu_holds() {
        let profile = crate::profile::tests::profile("Test", crate::ContainerKind::Pages);
        let mut found = Vec::new();
        commands(
            &profile,
            crate::window::edit_menu().upcast_ref(),
            "Edit",
            &mut found,
        );
        let from_menus = found.len();
        keyed(&profile, &mut found);
        let bold = found.iter().find(|c| c.action == "win.bold").unwrap();
        assert_eq!((bold.name.as_str(), bold.path.as_str()), ("Bold", "Text"));
        // Select All is in the menu, and is listed once, there.
        let all: Vec<_> = found
            .iter()
            .filter(|c| c.action == "win.select-all")
            .map(|c| c.path.as_str())
            .collect();
        assert_eq!(all, ["Edit"]);
        // A key that a widget handles runs no action.
        assert!(found[from_menus..].iter().all(|c| !c.action.is_empty()));
        assert!(!found.iter().any(|c| c.name == "Move by word"));
    }
}

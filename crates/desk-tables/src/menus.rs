// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menus of Desk Tables: what it adds to the menus of the shared
//! window (B-165 AC-10), the zoom of the bar of sheets, and the context
//! menus of a sheet, of a table or a chart in the sidebar, and of a table
//! on the canvas (NINT-16).

use adw::prelude::*;
use gtk::gio;

use desk_ui::i18n::tr;

use crate::PROFILE;

/// The sheet before and after the one shown, which the command search
/// finds by name and the keys of Numbers 15.4 reach.
pub(crate) fn go_to_sheet() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&PROFILE.item("win.previous-sheet"));
    menu.append_item(&PROFILE.item("win.next-sheet"));
    menu
}

/// What the View menu adds (NGNM-10): the pages of the sidebar of Desk
/// Tables, the formula bar and the zoom. The window adds Fullscreen.
pub(crate) fn view_section() -> gio::Menu {
    let panes = gio::Menu::new();
    panes.append_item(&PROFILE.item("win.sheets"));
    panes.append_item(&PROFILE.item("win.table-styles"));
    panes.append_item(&PROFILE.item("win.comments"));
    panes.append_item(&PROFILE.item("win.search"));
    panes.append_item(&PROFILE.item("win.formula-list"));
    let bars = gio::Menu::new();
    bars.append_item(&PROFILE.item("win.formula-bar"));
    bars.append_submenu(
        Some(&tr("_Zoom")),
        &desk_ui::zoom_menu(desk_ui::ContainerKind::Sheets),
    );
    let menu = gio::Menu::new();
    menu.append_section(Some(&tr("Sidebar")), &panes);
    menu.append_section(None, &bars);
    menu
}

/// What Insert adds (NGNM-10): the sheet, what goes in a table, and a
/// function.
pub(crate) fn insert_section() -> gio::Menu {
    let menu = gio::Menu::new();
    let sheet = gio::Menu::new();
    sheet.append_item(&PROFILE.item("win.add-sheet"));
    menu.append_section(None, &sheet);
    let table = gio::Menu::new();
    table.append_item(&PROFILE.item_as("win.add-row-above", &tr("Row _Above")));
    table.append_item(&PROFILE.item_as("win.add-row-below", &tr("Row _Below")));
    table.append_item(&PROFILE.item_as("win.add-column-before", &tr("Column B_efore")));
    table.append_item(&PROFILE.item_as("win.add-column-after", &tr("Column A_fter")));
    menu.append_section(None, &table);
    let other = gio::Menu::new();
    other.append_submenu(
        Some(&PROFILE.label("cell.function")),
        &crate::bars::function_menu(),
    );
    menu.append_section(None, &other);
    menu
}

/// The menu of the Add button of the sidebar: a new sheet, or a copy of
/// the one shown (NTAB-02).
pub(crate) fn add_sheet_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&PROFILE.item_as("win.add-sheet", &tr("_Blank Sheet")));
    menu.append_item(&PROFILE.item("win.duplicate-sheet"));
    menu
}

/// The menu of a sheet in the switcher of the bottom bar (NINT-16,
/// NTAB-02, NTAB-03).
pub(crate) fn sheet_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let edit = gio::Menu::new();
    edit.append_item(&PROFILE.item("win.rename-sheet"));
    edit.append_item(&PROFILE.item_as("win.duplicate-sheet", &tr("_Duplicate")));
    menu.append_section(None, &edit);
    let order = gio::Menu::new();
    order.append_item(&PROFILE.item("win.move-sheet('up')"));
    order.append_item(&PROFILE.item("win.move-sheet('down')"));
    menu.append_section(None, &order);
    let delete = gio::Menu::new();
    delete.append_item(&PROFILE.item("win.delete-sheet"));
    menu.append_section(None, &delete);
    menu
}

/// The menu of a table or a chart in the sidebar (NINT-16, NTAB-03).
pub(crate) fn item_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let order = gio::Menu::new();
    order.append_item(&PROFILE.item("win.move-item('up')"));
    order.append_item(&PROFILE.item("win.move-item('down')"));
    menu.append_section(None, &order);
    let sheet = gio::Menu::new();
    sheet.append_item(&PROFILE.item("win.move-item('previous-sheet')"));
    sheet.append_item(&PROFILE.item("win.move-item('next-sheet')"));
    menu.append_section(None, &sheet);
    let delete = gio::Menu::new();
    delete.append_item(&PROFILE.item("win.delete-item"));
    menu.append_section(None, &delete);
    menu
}

/// Fills `history` with Undo and Redo, each with the name of the change
/// it takes back or brings back, as Numbers 15.4 shows it (NDOC-08).
pub(crate) fn fill_history(history: &gio::Menu, undo: Option<&str>, redo: Option<&str>) {
    history.remove_all();
    history.append(Some(&desk_ui::undo_label(undo)), Some("win.undo"));
    history.append(Some(&desk_ui::redo_label(redo)), Some("win.redo"));
}

/// The context menu of a table on the canvas (NINT-16): undo, the rows
/// and columns, and the table itself. `history` is the section of Undo
/// and Redo, which the window fills before the menu opens.
pub(crate) fn table_menu(history: &gio::Menu) -> gio::Menu {
    let menu = gio::Menu::new();
    if history.n_items() == 0 {
        fill_history(history, None, None);
    }
    menu.append_section(None, history);
    let rows = gio::Menu::new();
    rows.append_item(&PROFILE.item("win.add-row-above"));
    rows.append_item(&PROFILE.item("win.add-row-below"));
    rows.append_item(&PROFILE.item("win.add-column-before"));
    rows.append_item(&PROFILE.item("win.add-column-after"));
    menu.append_section(None, &rows);
    let table = gio::Menu::new();
    table.append_item(&PROFILE.item("win.show-table-name"));
    table.append_item(&PROFILE.item("win.show-in-inspector"));
    table.append_item(&PROFILE.item_as("win.delete-item", &tr("_Delete Table")));
    menu.append_section(None, &table);
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menus of a window of Desk Tables, with what it adds, and its
    /// own: each menu that GTK shows together, with the label of the
    /// field Go to Page.
    fn all() -> Vec<(String, gio::MenuModel, String)> {
        let mut out = desk_ui::window_menus(&crate::PROFILE, &|menu| match menu {
            desk_ui::app_area::Menu::Main => None,
            desk_ui::app_area::Menu::View => Some(view_section().upcast()),
            desk_ui::app_area::Menu::Insert => Some(insert_section().upcast()),
            desk_ui::app_area::Menu::Search => None,
        });
        let go_to = String::new();
        let mut add = |name: &str, menu: gio::Menu| {
            out.push((name.to_owned(), menu.upcast(), go_to.clone()));
        };
        add("zoom", desk_ui::zoom_menu(desk_ui::ContainerKind::Sheets));
        add("go to sheet", go_to_sheet());
        add("Add Sheet", add_sheet_menu());
        add("sheet", sheet_menu());
        add("item", item_menu());
        for (undo, redo) in [
            (None, None),
            (Some("Typing"), None),
            (None, Some("Typing")),
            (Some("Typing"), Some("Typing")),
        ] {
            let history = gio::Menu::new();
            fill_history(&history, undo, redo);
            add("table", table_menu(&history));
        }
        add("data format", crate::bars::data_format_menu());
        add("more", crate::bars::more_menu());
        add("functions", crate::bars::function_menu());
        out
    }

    #[test]
    fn gnm_09_the_menus_with_what_tables_adds_have_keys_of_their_own() {
        // B-165 AC-10: the sections of Desk Tables join the menus of the
        // shared window.
        let found = desk_ui::menu_keys::clashes(&all);
        assert!(
            found.is_empty(),
            "{} keys shared:\n{}",
            found.len(),
            found.join("\n")
        );
    }

    #[test]
    fn b168_ac3_every_action_of_the_menus_is_in_the_register() {
        let search = crate::area::SheetsArea::search_menu().upcast();
        let mut missing: Vec<String> = all()
            .into_iter()
            .map(|(name, menu, _)| (name, menu))
            .chain([("search".to_owned(), search)])
            .flat_map(|(name, menu)| {
                desk_ui::commands::unregistered(&crate::PROFILE, &menu)
                    .into_iter()
                    .map(move |action| format!("{name}: {action}"))
            })
            .collect();
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "not in the register:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn ndoc_08_undo_and_redo_name_the_change() {
        let history = gio::Menu::new();
        fill_history(&history, Some("Rename Table"), None);
        let label = |index| {
            history
                .item_attribute_value(index, "label", None)
                .and_then(|v| v.get::<String>())
                .unwrap_or_default()
        };
        assert_eq!(label(0), "_Undo Rename Table");
        assert_eq!(label(1), "_Redo");
        // Filling again replaces the two items.
        fill_history(&history, None, Some("Typing"));
        assert_eq!(history.n_items(), 2);
        assert_eq!(label(0), "_Undo");
        assert_eq!(label(1), "_Redo Typing");
    }
}

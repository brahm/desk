// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menus of Desk Tables: what it adds to the menus of the shared
//! window (B-165 AC-10), the zoom of the bar of sheets, and the context
//! menus of a sheet, of a table or a chart in the sidebar, and of a table
//! on the canvas (NINT-16).

use gtk::gio;

use desk_ui::i18n::{tr, trc};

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
/// Tables, the formula bar, the rulers, the guides and the warnings. The
/// window adds Fullscreen and the zoom.
pub(crate) fn view_section() -> gio::Menu {
    let panes = gio::Menu::new();
    panes.append_item(&PROFILE.item("win.sheets"));
    panes.append_item(&PROFILE.item("win.table-styles"));
    panes.append_item(&PROFILE.item("win.comments"));
    panes.append_item(&PROFILE.item("win.search"));
    panes.append_item(&PROFILE.item("win.formula-list"));
    panes.append_item(&PROFILE.item("win.spelling"));
    let bars = gio::Menu::new();
    bars.append_item(&PROFILE.item("win.formula-bar"));
    // The rulers and the guides of a sheet, as in Numbers 16.0 (T171).
    bars.append_item(&PROFILE.item("win.ruler"));
    bars.append_submenu(
        Some(&tr("Gui_des")),
        &desk_ui::guides_menu(desk_ui::ContainerKind::Sheets),
    );
    // Show Warnings, as the View menu of Numbers 16.0 has it (T013).
    bars.append_item(&PROFILE.item("win.warnings"));
    desk_ui::append_author_colors(&bars);
    let menu = gio::Menu::new();
    menu.append_section(Some(&tr("Sidebar")), &panes);
    menu.append_section(None, &bars);
    menu
}

/// The rows and the columns of Insert.
fn lines_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_item(&PROFILE.item_as("win.table-add-row-above", &tr("Row _Above")));
    menu.append_item(&PROFILE.item_as("win.table-add-row-below", &tr("Row _Below")));
    menu.append_item(&PROFILE.item_as("win.table-add-column-before", &tr("Column B_efore")));
    menu.append_item(&PROFILE.item_as("win.table-add-column-after", &tr("Column A_fter")));
    menu
}

/// Insert, as mockup tables/61-menu-insert draws it (NGNM-10, B-234): the
/// sheet, what goes in a cell or in text, and the objects that have no
/// button. Web Video of the mockup stays out, as an online service (D-004).
/// The labels have keys of their own here, since a narrow window shows
/// these entries and the objects of the header bar in one menu.
pub(crate) fn insert_section() -> gio::Menu {
    let menu = gio::Menu::new();
    let sheet = gio::Menu::new();
    sheet.append_item(&PROFILE.item("win.add-sheet"));
    sheet.append_submenu(
        Some(&trc("insert menu", "Ro_ws and Columns")),
        &lines_menu(),
    );
    menu.append_section(None, &sheet);
    let text = gio::Menu::new();
    text.append_submenu(
        Some(&trc("insert menu", "_Formula")),
        &desk_ui::formula_menu(),
    );
    let objects = gio::Menu::new();
    objects.append_submenu(Some(&trc("insert menu", "Li_ne")), &desk_ui::line_menu());
    let other = gio::Menu::new();
    for (section, action, label) in [
        (
            &text,
            "win.insert-date",
            trc("insert menu", "_Date and Time"),
        ),
        (&text, "win.insert-link", trc("insert menu", "Lin_k…")),
        (
            &objects,
            "win.insert-equation",
            trc("insert menu", "_Equation…"),
        ),
        (
            &objects,
            "win.insert-image-gallery",
            trc("insert menu", "Image _Gallery"),
        ),
        (
            &objects,
            "win.record-audio",
            trc("insert menu", "_Record Audio…"),
        ),
        (
            &other,
            "win.special-characters",
            trc("insert menu", "S_pecial Characters…"),
        ),
        (&other, "win.insert-picture", trc("insert menu", "Ch_oose…")),
    ] {
        section.append_item(&PROFILE.item_as(action, &label));
    }
    for section in [&text, &objects, &other] {
        menu.append_section(None, section);
    }
    menu
}

/// The fields and the break of a text that the Insert menu of the mockup
/// does not draw, for the search of commands (T142, T147).
pub(crate) fn field_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for action in [
        "win.insert-page-number",
        "win.insert-page-count",
        "win.insert-file-name",
        "win.insert-column-break",
    ] {
        menu.append_item(&PROFILE.item(action));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use adw::prelude::*;
    use desk_ui::BarMenu;

    /// The menus of a window of Desk Tables, with what it adds, and its
    /// own: each menu that GTK shows together, with the label of the
    /// field Go to Page.
    fn all() -> Vec<(String, gio::MenuModel, String)> {
        let mut out = desk_ui::window_menus(&crate::PROFILE, &|menu| match menu {
            desk_ui::app_area::Menu::Main => None,
            desk_ui::app_area::Menu::View => Some(view_section().upcast()),
            desk_ui::app_area::Menu::Insert => Some(insert_section().upcast()),
            desk_ui::app_area::Menu::Search | desk_ui::app_area::Menu::Context => None,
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
        add("cells", desk_ui::cells_menu(&crate::PROFILE));
        for bar in [BarMenu::Column, BarMenu::Row, BarMenu::Table] {
            let menu = desk_ui::bar_menu(&crate::PROFILE, bar, "Total", false);
            add(&format!("{bar:?}"), menu);
        }
        out
    }

    #[test]
    fn t013_the_view_menu_has_document_warnings() {
        let bars = view_section().item_link(1, "section").unwrap();
        let actions: Vec<String> = (0..bars.n_items())
            .filter_map(|i| bars.item_attribute_value(i, "action", None)?.get())
            .collect();
        assert_eq!(actions, ["win.formula-bar", "win.ruler", "win.warnings"]);
        // Guides is a submenu between them, as in Numbers (T171).
        assert!(bars.item_link(2, "submenu").is_some());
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
    fn w129_the_menu_of_a_table_does_not_offer_to_make_it_text() {
        // W129 AC-10: only Desk Writer converts tables and text.
        let menu = desk_ui::bar_menu(&crate::PROFILE, BarMenu::Table, "Total", false);
        let actions: Vec<String> = (0..menu.n_items())
            .filter_map(|i| menu.item_link(i, "section"))
            .flat_map(|section| {
                (0..section.n_items())
                    .filter_map(|i| section.item_attribute_value(i, "action", None)?.get())
                    .collect::<Vec<String>>()
            })
            .collect();
        assert!(actions.iter().any(|a| a == "win.copy-style"));
        assert!(!actions.iter().any(|a| a == "win.table-to-text"));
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
}

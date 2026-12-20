// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Desk Tables, the spreadsheet app of Desk.
//!
//! Desk Tables aims at feature parity and document compatibility with
//! Numbers '09, and saves documents as ODF spreadsheets.

mod area;
mod bars;
mod canvas;
mod inspector;
mod menus;

use desk_ui::commands::{Command, Needs, Section};
use desk_ui::gtk::glib;
use desk_ui::i18n::n_;
use desk_ui::{AppInfo, ContainerKind, Level, Profile, Setting};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Tables",
    name: "Desk Tables",
    version: env!("CARGO_PKG_VERSION"),
};

/// The commands that only Desk Tables has, with the keys decided for
/// interface B on 2026-11-14: Alt and the arrows add rows and columns,
/// Ctrl+Shift+F shows the formula list, and Ctrl+Shift+T the table styles.
/// Ctrl+PageUp and Ctrl+PageDown switch the document tabs, as in GNOME,
/// so the sheets take Alt (D-023).
const COMMANDS: &[Command] = &[
    Command::run(
        "win.formula-list",
        n_("Show the formula list"),
        &["<Control><Shift>f"],
        Section::Panes,
        Needs::Nothing,
    ),
    Command::run(
        "win.table-styles",
        n_("Show the table styles in the sidebar"),
        &["<Control><Shift>t"],
        Section::Panes,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Delete the table selected"),
        &["Delete"],
        Section::Objects,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Select the table, then nothing"),
        &["Escape"],
        Section::Objects,
        Needs::Nothing,
    ),
    Command::run(
        "win.previous-sheet",
        n_("Previous sheet"),
        &["<Alt>Page_Up"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::run(
        "win.next-sheet",
        n_("Next sheet"),
        &["<Alt>Page_Down"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Move to another cell"),
        &["Left", "Right", "Up", "Down"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Next or previous cell in the row"),
        &["Tab", "<Shift>Tab"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Next cell in the column"),
        &["Return"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Select cells"),
        &["<Shift>Left", "<Shift>Right", "<Shift>Up", "<Shift>Down"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::run(
        "win.add-row-above",
        n_("Add a row above"),
        &["<Alt>Up"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::run(
        "win.add-row-below",
        n_("Add a row below"),
        &["<Alt>Down"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::run(
        "win.add-column-before",
        n_("Add a column before"),
        &["<Alt>Left"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::run(
        "win.add-column-after",
        n_("Add a column after"),
        &["<Alt>Right"],
        Section::Container,
        Needs::Nothing,
    ),
];

/// What the shared window reads to be the window of Desk Tables.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Sheets,
    files: None,
    guide: false,
    commands: COMMANDS,
    levels: &[Level::Format, Level::Data, Level::Sheet],
    area: Some(area::SheetsArea::blank),
    settings: &[
        Setting::NewSpreadsheets,
        Setting::HeaderNamesAsLabels,
        Setting::CellSuggestions,
    ],
};

fn main() -> glib::ExitCode {
    desk_ui::run(&PROFILE)
}

#[cfg(test)]
mod tests {
    use desk_ui::gtk::gio;

    #[test]
    fn app_id_is_valid() {
        assert!(gio::Application::id_is_valid(super::APP.id));
    }

    #[test]
    fn int_23_the_profile_has_a_guide_when_one_is_installed_under_its_id() {
        // F1 and Help open the guide that ci/update-help.sh installs under
        // the id of the app (INT-23, D-016, B-165 AC-1).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let script = std::fs::read_to_string(root.join("ci/update-help.sh")).unwrap();
        let installed = script.contains(&format!("app={}\n", super::APP.id));
        assert_eq!(super::PROFILE.guide, installed);
    }

    #[test]
    fn ngnm_11_the_register_of_the_app_has_one_command_for_each_key() {
        // Each action once, each key one that GTK knows, and no two
        // commands of the app with one key; a key of the app takes the key
        // of a shared command (B-168 AC-2, AC-5).
        assert_eq!(
            desk_ui::commands::problems(&super::PROFILE),
            Vec::<String>::new()
        );
    }

    #[test]
    fn nint_07_the_shortcuts_decided_for_tables_are_set() {
        let keys = |action: &str| {
            super::COMMANDS
                .iter()
                .find(|c| c.action == Some(action))
                .map(|c| c.keys.to_vec())
                .unwrap_or_default()
        };
        // Decided on 2026-11-14 and approved again on 2026-11-15. The keys
        // the shared window sets, Ctrl+/ for the command search, F9 for the
        // sidebar, Ctrl+Alt+I for the Inspector and Ctrl+Alt+F for the
        // search results, are pressed by tests/ui/tables.py (B-165 AC-11).
        assert_eq!(keys("win.formula-list"), ["<Control><Shift>f"]);
        assert_eq!(keys("win.table-styles"), ["<Control><Shift>t"]);
        assert_eq!(keys("win.add-row-above"), ["<Alt>Up"]);
        assert_eq!(keys("win.add-row-below"), ["<Alt>Down"]);
        assert_eq!(keys("win.add-column-before"), ["<Alt>Left"]);
        assert_eq!(keys("win.add-column-after"), ["<Alt>Right"]);
    }

    #[test]
    fn app_has_its_icons() {
        assert!(desk_ui::has_icon(super::APP.id));
        assert!(desk_ui::has_icon(&format!("{}-symbolic", super::APP.id)));
    }
}

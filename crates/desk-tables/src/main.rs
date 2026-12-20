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
mod shortcuts;

use desk_ui::gtk::glib;
use desk_ui::{AppInfo, ContainerKind, Keys, Level, Profile, Setting};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Tables",
    name: "Desk Tables",
    version: env!("CARGO_PKG_VERSION"),
};

/// The keys of the commands that only Desk Tables has, as decided for
/// interface B on 2026-11-14: Alt and the arrows add rows and columns,
/// Ctrl+Shift+F shows the formula list, and Ctrl+Shift+T the table styles.
/// Ctrl+PageUp and Ctrl+PageDown switch the document tabs, as in GNOME,
/// so the sheets take Alt (D-023).
const KEYS: &[Keys] = &[
    ("win.formula-list", &["<Control><Shift>f"]),
    ("win.table-styles", &["<Control><Shift>t"]),
    ("win.add-row-above", &["<Alt>Up"]),
    ("win.add-row-below", &["<Alt>Down"]),
    ("win.add-column-before", &["<Alt>Left"]),
    ("win.add-column-after", &["<Alt>Right"]),
    ("win.previous-sheet", &["<Alt>Page_Up"]),
    ("win.next-sheet", &["<Alt>Page_Down"]),
    // Duplicate, which the shared window binds only in an app that saves
    // its documents to files.
    ("win.duplicate", &["<Control><Shift>d"]),
];

/// What the shared window reads to be the window of Desk Tables.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Sheets,
    files: None,
    guide: false,
    keys: KEYS,
    levels: &[Level::Format, Level::Data, Level::Sheet],
    area: Some(area::SheetsArea::blank),
    shortcuts: shortcuts::SECTIONS,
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
    fn ngnm_11_every_shortcut_is_one_gtk_knows() {
        for (action, keys) in super::KEYS {
            assert!(gio::Action::parse_detailed_name(action).is_ok(), "{action}");
            for key in *keys {
                // The modifiers, then a key that GDK knows by name.
                for modifier in key.split('>').filter(|m| m.starts_with('<')) {
                    assert!(["<Control", "<Shift", "<Alt"].contains(&modifier), "{key}");
                }
                let name = key.rsplit('>').next().unwrap();
                assert!(desk_ui::gtk::gdk::Key::from_name(name).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn nint_07_the_shortcuts_decided_for_tables_are_set() {
        let keys = |action: &str| {
            super::KEYS
                .iter()
                .find(|(a, _)| *a == action)
                .map(|(_, k)| k.to_vec())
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
        // No two actions of the app share a key; the shared window takes a
        // key of the app from any command of its own (desk_ui::run).
        let mut all: Vec<&str> = super::KEYS
            .iter()
            .flat_map(|(_, k)| k.iter().copied())
            .collect();
        all.sort_unstable();
        let count = all.len();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    #[test]
    fn app_has_its_icons() {
        assert!(desk_ui::has_icon(super::APP.id));
        assert!(desk_ui::has_icon(&format!("{}-symbolic", super::APP.id)));
    }
}

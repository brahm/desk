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
use desk_ui::{AppInfo, ContainerKind, Keys, Level, Profile};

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
    fn app_has_its_icons() {
        assert!(desk_ui::has_icon(super::APP.id));
        assert!(desk_ui::has_icon(&format!("{}-symbolic", super::APP.id)));
    }
}

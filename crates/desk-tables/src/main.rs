// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Desk Tables, the spreadsheet app of Desk.
//!
//! Desk Tables aims at feature parity and document compatibility with
//! Numbers '09, and saves documents as ODF spreadsheets.

use desk_ui::gtk::glib;
use desk_ui::{AppInfo, ContainerKind, Level, Profile};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Tables",
    name: "Desk Tables",
    version: env!("CARGO_PKG_VERSION"),
};

/// What the shared window reads to be the window of Desk Tables.
// TODO(B-165): its keys are still set by its own window, until part 5 of
// phase C1.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Sheets,
    files: None,
    guide: false,
    keys: &[],
    // Desk Tables keeps a window of its own until part 5 of C1.
    levels: &[Level::Format, Level::Data, Level::Sheet],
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

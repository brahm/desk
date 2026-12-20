// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Desk Slides, the presentation app of Desk.
//!
//! Desk Slides aims at feature parity and document compatibility with
//! Keynote '09, and saves documents as ODF presentations.

use desk_ui::commands::{Command, Needs, Section};
use desk_ui::gtk::glib;
use desk_ui::i18n::n_;
use desk_ui::{AppInfo, ContainerKind, Level, Profile, Setting};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Slides",
    name: "Desk Slides",
    version: env!("CARGO_PKG_VERSION"),
};

/// What the shared window reads to be the window of Desk Slides. It
/// opens and saves no file yet, so a window starts a presentation.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Slides,
    files: None,
    guide: false,
    // The shortcuts approved on 14/11/2026: Ctrl+M for a new slide,
    // Ctrl+Shift+H to skip it and F5 to play (KGNM-11).
    commands: &[
        Command::run(
            "win.new-slide",
            n_("New slide"),
            &["<Control>m"],
            Section::Container,
            Needs::Nothing,
        ),
        Command::run(
            "win.skip-slide",
            n_("Skip the slide"),
            &["<Control><Shift>h"],
            Section::Container,
            Needs::Nothing,
        ),
        Command::run(
            "win.play",
            n_("Play the presentation"),
            &["F5"],
            Section::Container,
            Needs::Nothing,
        ),
    ],
    levels: &[Level::Format, Level::Animate, Level::Document],
    area: None,
    settings: &[
        Setting::NewPresentations,
        Setting::SlideLayouts,
        Setting::VerticalRuler,
        Setting::Slideshow,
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
    fn b168_ac5_the_register_of_the_app_has_one_command_for_each_key() {
        assert_eq!(
            desk_ui::commands::problems(&super::PROFILE),
            Vec::<String>::new()
        );
    }

    #[test]
    fn app_has_its_icons() {
        assert!(desk_ui::has_icon(super::APP.id));
        assert!(desk_ui::has_icon(&format!("{}-symbolic", super::APP.id)));
    }
}

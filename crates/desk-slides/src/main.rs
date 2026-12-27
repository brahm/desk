// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Desk Slides, the presentation app of Desk.
//!
//! Desk Slides aims at feature parity and document compatibility with
//! Keynote '09, and saves documents as ODF presentations.

use std::path::Path;

use desk_filters::files::{self, Format};
use desk_ui::commands::{Command, Needs, Section, When};
use desk_ui::gtk::glib;
use desk_ui::i18n::{n_, tr};
use desk_ui::{
    AppInfo, CellsMenu, ContainerKind, Document, Level, Look, OpenError, Opened, Opener, Profile,
    Protection, Setting, StartTemplate, TemplateFormat, TemplateSection,
};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Slides",
    name: "Desk Slides",
    version: env!("CARGO_PKG_VERSION"),
    metainfo: None,
};

/// The files of Desk Slides: OpenDocument presentations (SF-13).
const OPENER: Opener = Opener {
    filters: &[(n_("OpenDocument Presentation"), &["odp", "otp"])],
    open,
    saves: (n_("OpenDocument Presentation"), "odp"),
    save,
    objects: None,
    word: None,
    epub: None,
    merge_tables: None,
    template: Some(TemplateFormat {
        name: n_("OpenDocument Presentation Template"),
        extension: "otp",
        media_type: desk_filters::PRESENTATION_TEMPLATE_TYPE,
        save: save_template,
        thumbnail: desk_filters::thumbnail_at,
        title: n_("Choose a Theme"),
        about: n_("Start a new presentation, or open an OpenDocument presentation."),
        // TODO(B-252): the other themes and the size of the slide.
        sections: &[TemplateSection {
            title: n_("Basic"),
            templates: &[StartTemplate {
                target: "blank",
                name: n_("White"),
                look: Look::Slide,
            }],
        }],
        start: |_| desk_ui::with_ready_styles(Document::new_presentation()),
    }),
};

/// Reads an OpenDocument presentation.
fn open(path: &Path, password: Option<&str>) -> Result<Opened, OpenError> {
    match Format::of(path) {
        Some(format @ (Format::Odp | Format::Otp)) => {
            files::read(path, format, password, (&tr("Sheet"), &tr("Table")))
        }
        _ => Err(OpenError::Failed(tr(
            "Desk Slides opens OpenDocument presentations (.odp).",
        ))),
    }
}

/// Writes a presentation as an OpenDocument presentation, with its
/// preview, or encrypted with its password and no preview (W026).
fn save(
    document: &Document,
    thumbnail: Option<&[u8]>,
    protection: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    files::write(document, Format::Odp, thumbnail, protection)
}

/// Writes a presentation as an OpenDocument presentation template, as
/// [`save`] writes a presentation (S017, DOC-13).
fn save_template(
    document: &Document,
    thumbnail: Option<&[u8]>,
    protection: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    files::write(document, Format::Otp, thumbnail, protection)
}

/// What the shared window reads to be the window of Desk Slides.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Slides,
    files: Some(&OPENER),
    guide: false,
    commands: &[
        // ⌥⌘0 and ⌃⌘G in Keynote 16.0 (D-102).
        Command::run(
            "win.zoom('fit-page')",
            n_("Fit Slide"),
            &["<Control><Alt>0"],
            Section::Panes,
            Needs::Slides,
        ),
        Command::run(
            "win.go-to",
            n_("Go to Slide"),
            &["<Control><Shift>j"],
            Section::Panes,
            Needs::Slides,
        )
        .iwork(n_("Slide…"))
        .when(When::Pages),
        // Off until phase S5 writes the format (S168).
        Command::menu("win.export-powerpoint", n_("Power_Point…")),
    ],
    levels: &[Level::Format, Level::Animate, Level::Document],
    area: None,
    settings: &[
        Setting::NewPresentations,
        Setting::ScaleImages,
        Setting::SlideLayouts,
        Setting::VerticalRuler,
        Setting::Slideshow,
    ],
    exports: &["win.export-pdf", "win.export-powerpoint"],
    cells: CellsMenu::TEXT,
};

fn main() -> glib::ExitCode {
    desk_ui::run(&PROFILE)
}

#[cfg(test)]
mod tests {
    use desk_ui::gtk::gio;

    /// B-307: Undo, Redo and the file keep what actions at random do.
    #[test]
    fn b307_actions_at_random_are_undone_redone_and_saved() {
        let path = std::env::temp_dir().join(format!("desk-b307-{}.odp", std::process::id()));
        let reopen = |document: &desk_ui::Document| {
            std::fs::write(&path, super::save(document, None, None).unwrap()).unwrap();
            super::open(&path, None).unwrap().document
        };
        desk_ui::act_at_random(|_| desk_ui::Document::new_presentation(), reopen);
        let _ = std::fs::remove_file(&path);
    }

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

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Keyboard Shortcuts dialog, which Help lists in Pages (INT-21),
//! made from the register of commands (B-168 AC-6): it has no list of its
//! own.

use crate::commands::{Command, Section};
use crate::i18n::{n_, tr};
use crate::profile::Profile;

/// The title of a section of the dialog.
pub(crate) fn title(section: Section, profile: &Profile) -> &'static str {
    match section {
        Section::Windows => n_("Windows"),
        Section::Panes => n_("Panes"),
        Section::Text => n_("Text"),
        Section::Objects => n_("Objects"),
        Section::Container => profile.container_title(),
    }
}

/// The sections of the dialog of `profile`, each with its title and its
/// commands that have keys, in the order of the register.
pub(crate) fn sections(profile: &Profile) -> Vec<(&'static str, Vec<&'static Command>)> {
    Section::ALL
        .iter()
        .map(|&section| {
            let commands = profile
                .commands()
                .filter(|c| c.section == section && !c.keys.is_empty())
                .collect();
            (title(section, profile), commands)
        })
        .filter(|(_, commands): &(_, Vec<_>)| !commands.is_empty())
        .collect()
}

/// The Keyboard Shortcuts dialog of the app, for `win.shortcuts`.
pub fn dialog(profile: &Profile) -> adw::ShortcutsDialog {
    let dialog = adw::ShortcutsDialog::new();
    for (title, commands) in sections(profile) {
        let section = adw::ShortcutsSection::new(Some(&tr(title)));
        for command in commands {
            section.add(adw::ShortcutsItem::new(
                &tr(command.name),
                &command.keys.join(" "),
            ));
        }
        dialog.add(section);
    }
    dialog
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ContainerKind;
    use crate::profile::tests::profile;

    fn names(container: ContainerKind) -> Vec<(&'static str, Vec<&'static str>)> {
        sections(&profile("Test", container))
            .into_iter()
            .map(|(title, commands)| (title, commands.iter().map(|c| c.name).collect()))
            .collect()
    }

    #[test]
    fn int_21_b168_ac6_the_dialog_lists_the_register_in_the_sections_of_the_mockup() {
        let pages = names(ContainerKind::Pages);
        let titles: Vec<&str> = pages.iter().map(|(t, _)| *t).collect();
        assert_eq!(titles, ["Windows", "Panes", "Text", "Objects", "Pages"]);
        let all: Vec<&str> = pages.iter().flat_map(|(_, n)| n.clone()).collect();
        for name in ["Bold", "Show ruler", "Group", "Next comment", "Quit"] {
            assert!(all.contains(&name), "{name}");
        }
        // The test profile has no files and no guide.
        assert!(!all.contains(&"Save"));
        assert!(!all.contains(&"Help"));
        // Slides have comments (S158), and no Screen View.
        let slides: Vec<&str> = names(ContainerKind::Slides)
            .into_iter()
            .flat_map(|(_, n)| n)
            .collect();
        assert!(slides.contains(&"Bold") && slides.contains(&"Next comment"));
        assert!(!slides.contains(&"Screen View"));
    }
}

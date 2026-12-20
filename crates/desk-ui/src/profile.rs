// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The profile of an app: what the shared window reads to become the
//! window of Desk Writer, Desk Tables or Desk Slides (D-058, D-059,
//! B-165).
//!
//! An app is a profile and a short `main`. The profile is static data and
//! functions. A component reads it and never asks which app is running,
//! so a function the apps share is built once. The fields come with the
//! part of phase C1 that reads them (docs/phases/C1.md).

use crate::app_area::NewArea;
use crate::inspector::Level;
use crate::preferences::Setting;
use crate::shortcuts::Section;
use crate::{AppInfo, Opener};

/// What the documents of an app hold: the surface that its canvas shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// Pages: a text document or a page layout document.
    Pages,
    /// Sheets, with tables and charts on them.
    Sheets,
    /// Slides, with their presenter notes.
    Slides,
}

/// A command of the app and the keys that run it, as GTK writes them:
/// `("win.play", &["F5"])`.
pub type Keys = (&'static str, &'static [&'static str]);

/// What the shared window needs to know about an app.
pub struct Profile {
    /// The id, the name and the version of the app.
    pub info: AppInfo,
    /// What its documents hold.
    pub container: ContainerKind,
    /// How it opens and saves documents; none while the app has no file
    /// format of its own, and its window then starts a new document.
    pub files: Option<&'static Opener>,
    /// Whether it has a guide in Mallard, installed under its id, which
    /// F1 and Help in the main menu open in Yelp (INT-23, D-016).
    pub guide: bool,
    /// The keys of the commands that only this app has.
    pub keys: &'static [Keys],
    /// The levels of its Inspector, in their order (AC-15). The frame
    /// has Format and Document, and Animate where this lists it; the
    /// area of the app brings the panes of the others.
    pub levels: &'static [Level],
    /// The document area of an app that draws its own documents, such as
    /// the sheets of Desk Tables; none for the pages of the text editor
    /// (B-165 AC-2).
    pub area: Option<NewArea>,
    /// The sections of its Keyboard Shortcuts dialog; empty for the ones
    /// of the text editor (B-165 AC-11).
    pub shortcuts: &'static [Section],
    /// The rows and the pages of the Preferences that only this app has
    /// (B-153 AC-1).
    pub settings: &'static [Setting],
}

impl Profile {
    /// Whether the documents of the app are presentations (KINT-05).
    pub(crate) fn presents(&self) -> bool {
        self.container == ContainerKind::Slides
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A profile with no files, no guide and no keys of its own, for the
    /// tests that build a window or a menu.
    pub(crate) const fn profile(name: &'static str, container: ContainerKind) -> Profile {
        Profile {
            info: AppInfo {
                id: "org.example.Desk",
                name,
                version: "0",
            },
            container,
            files: None,
            guide: false,
            keys: &[],
            levels: match container {
                ContainerKind::Slides => &[Level::Format, Level::Animate, Level::Document],
                _ => &[Level::Format, Level::Document],
            },
            area: None,
            shortcuts: &[],
            settings: &[],
        }
    }

    #[test]
    fn b165_ac1_only_a_profile_of_slides_presents() {
        assert!(profile("Slides", ContainerKind::Slides).presents());
        assert!(!profile("Pages", ContainerKind::Pages).presents());
        assert!(!profile("Sheets", ContainerKind::Sheets).presents());
    }
}

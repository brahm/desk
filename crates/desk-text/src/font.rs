// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The font of some glyphs.

use parley::fontique::Synthesis;
use parley::layout::Run;
use parley::{Brush, FontData};
use skrifa::instance::Location;
use skrifa::{FontRef, MetadataProvider};

/// The font of some glyphs: a font file and, when one file holds every
/// weight, where the glyphs stand on its axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// The font file.
    pub file: FontData,
    /// What the style asks of a file that has axes.
    synthesis: Synthesis,
}

impl Font {
    /// The font of a run that Parley shaped.
    pub(crate) fn of<B: Brush>(run: &Run<'_, B>) -> Self {
        Self {
            file: run.font().clone(),
            synthesis: run.synthesis(),
        }
    }

    /// The font read, and its place on its axes, none for a file that is
    /// not a font.
    pub(crate) fn read(&self) -> Option<(FontRef<'_>, Location)> {
        let font = FontRef::from_index(self.file.data.as_ref(), self.file.index).ok()?;
        let place = font.axes().location(self.synthesis.variation_settings());
        Some((font, place))
    }

    /// The place of the font on its axes as Cairo reads it, such as
    /// `wght=700`: empty for the glyphs as the file draws them.
    pub fn variations(&self) -> String {
        let settings = self.synthesis.variation_settings().iter();
        let settings: Vec<_> = settings.map(|(tag, to)| format!("{tag}={to}")).collect();
        settings.join(",")
    }
}

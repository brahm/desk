// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How tall a line is by its fonts, in print and in Screen View, as Pages
//! measures them (DOC-05, PXV-01).

use desk_model::{Baseline, CharFormat, LineSpacing};
use parley::FontData;

use crate::annotations::annotation_room;
use crate::fonts::{PagesFont, pages_font};

/// The box of a run on a line, in whole points as Pages rounds it: how far
/// it reaches over and under the baseline, its leading and its descent.
#[derive(Clone, Copy)]
pub(crate) struct RunBox {
    pub(crate) over: f32,
    pub(crate) under: f32,
    pub(crate) leading: f32,
    /// The part of the leading that a multiple of line spacing leaves as
    /// it is: all of it under the text, none of it over the text, which
    /// Pages scales with the line, as the font has it, before it is
    /// rounded to a whole point (FMT-14).
    pub(crate) fixed: f32,
    pub(crate) descent: f32,
    /// How much lower than `over` Pages 15.4 puts the baseline: it keeps
    /// the box of the line on whole points, but sets the text on the
    /// bottom of the box with the unrounded descent and leading under it
    /// (B-020). It can be negative.
    pub(crate) rise: f32,
}

impl RunBox {
    pub(crate) fn max(self, other: Self) -> Self {
        Self {
            over: self.over.max(other.over),
            under: self.under.max(other.under),
            leading: self.leading.max(other.leading),
            fixed: self.fixed.max(other.fixed),
            descent: self.descent.max(other.descent),
            // The rise of the run whose ascent sets the baseline.
            rise: if other.over > self.over {
                other.rise
            } else if self.over > other.over {
                self.rise
            } else {
                self.rise.max(other.rise)
            },
        }
    }
}

/// How far a run is raised for a superscript, or lowered (negative) for a
/// subscript. Pages 15.4 raises a superscript until the top of its
/// capitals meets the top of the capitals of the text at full size, as
/// measured in its PDFs (FMT-06, B-022), where Pages '09 raised it until
/// the top of its text met the top of the text; a font that does not say
/// how tall its capitals are is raised as Pages '09 did. A subscript is
/// lowered until its bottom meets the bottom of the text. `size` is the
/// size of the run and `metrics` its font's metrics at that size.
pub(crate) fn script_shift(
    format: &CharFormat,
    size: f32,
    metrics: &parley::FontMetrics,
    font: &FontData,
) -> f32 {
    let full = format.font_size.to_pt() as f32 / size - 1.0;
    let (ascent, descent, _, _) = vertical_metrics(format, size, metrics);
    match format.baseline {
        Baseline::Normal => 0.0,
        Baseline::Superscript => cap_height(font).map_or(ascent, |cap| cap * size) * full,
        Baseline::Subscript => -descent * full,
    }
}

/// The height of the capitals of a font, in ems, when the font says it.
pub(crate) fn cap_height(font: &FontData) -> Option<f32> {
    use skrifa::raw::TableProvider;
    let font = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let units = f32::from(font.head().ok()?.units_per_em());
    let cap = f32::from(font.os2().ok()?.s_cap_height()?);
    (cap > 0.0).then_some(cap / units)
}

/// Where the leading of a line goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeadingPlace {
    /// Over the text, as Pages puts it with Apple's own fonts.
    Above,
    /// Under the text, as Pages puts it with fonts that have a line gap.
    Below,
    /// Split around the text, as Parley splits it, the larger half below.
    Around,
}

/// The ascent, descent and leading of a run in points, and where its
/// leading goes: those Pages uses for its family and weight when they were
/// measured (DOC-05), otherwise those of its font. `size` is the size of
/// the run and `metrics` its font's metrics at that size.
pub(crate) fn vertical_metrics(
    format: &CharFormat,
    size: f32,
    metrics: &parley::FontMetrics,
) -> (f32, f32, f32, LeadingPlace) {
    match pages_font(&format.font_family, format.weight.value(), format.italic) {
        // A fifth of the height above the text, where the leading of the
        // face rounds to nothing.
        Some(PagesFont {
            ascent,
            descent,
            leading,
            fifth: true,
            ..
        }) if (leading * size).round() == 0.0 => (
            ascent * size,
            descent * size,
            (ascent + descent) * size / 5.0,
            LeadingPlace::Above,
        ),
        Some(PagesFont {
            ascent,
            descent,
            leading,
            leading_above,
            ..
        }) => (
            ascent * size,
            descent * size,
            leading * size,
            if leading_above {
                LeadingPlace::Above
            } else {
                LeadingPlace::Below
            },
        ),
        None => (
            metrics.ascent,
            metrics.descent,
            metrics.leading,
            LeadingPlace::Around,
        ),
    }
}

/// A length of the document, kept in thousandths of a point, as a
/// double again: what Pages computes with before it rounds to a float.
pub(crate) fn millipoints(points: f32) -> f64 {
    (f64::from(points) * 1000.0).round() / 1000.0
}

/// The line spacings of Screen View of Pages 15.4, as multiples of the
/// height of a line without its leading, and the line spacing, as a
/// multiple of single, up to which each applies, ties to the lower: the
/// midpoints between them. Whatever the paragraph sets, the line takes the
/// level its spacing falls in (step 19j of W1, 5,261 values swept in
/// steps of 1/240 without a miss).
const SCREEN_LINE_LEVELS: [(f32, f32); 3] = [(1.175, 1.1), (1.375, 1.25), (1.75, 1.5)];

/// The multiple of the line without its leading that Screen View spaces a
/// line by, for a line spacing and a line whose natural height, the
/// ascent, descent and leading of its font unrounded, is `natural` points
/// on the screen. A distance (at least, exactly, between) counts as a
/// multiple of that height, so it may fall a level as the Text Size grows
/// (step 19j).
pub(crate) fn screen_multiple(spacing: LineSpacing, natural: f32) -> f32 {
    let lines = match spacing {
        LineSpacing::Multiple { percent } => percent as f32 / 100.0,
        LineSpacing::AtLeast(length)
        | LineSpacing::Exactly(length)
        | LineSpacing::Between(length) => length.to_pt() as f32 / natural.max(f32::MIN_POSITIVE),
    };
    SCREEN_LINE_LEVELS
        .iter()
        .find(|(to, _)| lines <= *to)
        .map_or(2.0, |(_, multiple)| *multiple)
}

/// A run as Screen View of Pages 15.4 measures its line, in points of the
/// document (steps 19i and 19j of W1, every baseline of 364 and 105
/// captures to the pixel). The ascent, the descent and the leading are
/// each rounded to a whole point on the screen; the line without its
/// leading, H0, is their sum less the leading unrounded.
#[derive(Clone, Copy)]
pub(crate) struct ScreenLine {
    /// The part of H0 over the baseline: H0 less the descent unrounded.
    pub(crate) over: f32,
    /// The descent, unrounded.
    pub(crate) descent: f32,
    /// The leading, unrounded.
    pub(crate) leading: f32,
    /// The ascent, descent and leading unrounded, which a distance of line
    /// spacing is compared with.
    pub(crate) natural: f32,
}

impl ScreenLine {
    /// A line with runs of several sizes and fonts takes the largest of
    /// each part (step 19j, 105 cases).
    pub(crate) fn max(self, other: Self) -> Self {
        Self {
            over: self.over.max(other.over),
            descent: self.descent.max(other.descent),
            leading: self.leading.max(other.leading),
            natural: self.natural.max(other.natural),
        }
    }

    /// H0, which line spacing multiplies and which space between
    /// paragraphs counts in quarters.
    pub(crate) fn height(self) -> f32 {
        self.over + self.descent
    }
}

/// How Screen View measures the line of a run at a Text Size of `zoom`.
/// `size` is the size of the run and `metrics` its font's metrics at that
/// size.
pub(crate) fn screen_line(
    format: &CharFormat,
    size: f32,
    metrics: &parley::FontMetrics,
    zoom: f32,
) -> ScreenLine {
    let scaled = parley::FontMetrics {
        ascent: metrics.ascent * zoom,
        descent: metrics.descent * zoom,
        leading: metrics.leading * zoom,
        ..*metrics
    };
    let (ascent, descent, leading, _) = vertical_metrics(format, size * zoom, &scaled);
    let whole = ascent.round() + descent.round() + leading.round();
    // The room of readings and marks, as in print (W071).
    let (above, below) = annotation_room(format, size);
    ScreenLine {
        over: (whole - leading - descent) / zoom + above,
        descent: descent / zoom + below,
        leading: leading / zoom,
        natural: (ascent + descent + leading) / zoom,
    }
}

/// The box of a run, in whole points: Pages rounds the ascent, the descent
/// and the leading each to a whole point. A shift of the baseline moves
/// the box.
pub(crate) fn run_box(format: &CharFormat, size: f32, metrics: &parley::FontMetrics) -> RunBox {
    let (exact, exact_descent, exact_leading, place) = vertical_metrics(format, size, metrics);
    let (ascent, descent, leading) = (exact.round(), exact_descent.round(), exact_leading.round());
    let over = match place {
        LeadingPlace::Above => ascent + leading,
        LeadingPlace::Below => ascent,
        LeadingPlace::Around => ascent + (leading / 2.0).floor(),
    };
    let raise = (format.baseline_shift.to_pt() as f32).round();
    let (above, below) = annotation_room(format, size);
    RunBox {
        over: over + raise + above,
        under: ascent + descent + leading - over - raise + below,
        leading,
        fixed: match place {
            LeadingPlace::Above => 0.0,
            LeadingPlace::Below | LeadingPlace::Around => exact_leading,
        },
        descent,
        // Pages 15.4 sets the text on the bottom of the rounded box: the
        // unrounded descent, and the unrounded leading when some of it is
        // under the text, up from the bottom (B-020).
        rise: ascent + descent + leading
            - exact_descent
            - match place {
                LeadingPlace::Above => 0.0,
                LeadingPlace::Below | LeadingPlace::Around => exact_leading,
            }
            - over,
    }
}

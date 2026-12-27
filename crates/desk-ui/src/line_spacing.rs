// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The spacing between the lines of a paragraph, in the Spacing group of
//! the Inspector: its kind and its measure, as the Spacing of iWork 16.0
//! has them (FMT-14).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{Length, LineSpacing, ParaAttrs, ParaFormat};

use crate::editing::Format;
use crate::fill_rows::combo;
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::rows;

/// The largest distance between lines, in points.
const MOST_POINTS: f64 = 1584.0;

/// A line of text on its own, in sizes of its font, where a kind of
/// spacing starts from what another one showed (D-180).
const NATURAL: f64 = 1.2;

/// The kinds of spacing, in the order of their menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Lines,
    AtLeast,
    Exactly,
    Between,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Lines, Self::AtLeast, Self::Exactly, Self::Between];

    fn name(self) -> String {
        match self {
            Self::Lines => tr("Lines"),
            Self::AtLeast => tr("At Least"),
            Self::Exactly => tr("Exactly"),
            Self::Between => tr("Between"),
        }
    }

    fn of(spacing: LineSpacing) -> Self {
        match spacing {
            LineSpacing::Multiple { .. } => Self::Lines,
            LineSpacing::AtLeast(_) => Self::AtLeast,
            LineSpacing::Exactly(_) => Self::Exactly,
            LineSpacing::Between(_) => Self::Between,
        }
    }

    /// The spacing of this kind with a measure, in lines or in points.
    fn spacing(self, measure: f64) -> LineSpacing {
        let points = Length::from_pt(measure);
        match self {
            Self::Lines => LineSpacing::Multiple {
                percent: (measure * 100.0).round() as u32,
            },
            Self::AtLeast => LineSpacing::AtLeast(points),
            Self::Exactly => LineSpacing::Exactly(points),
            Self::Between => LineSpacing::Between(points),
        }
    }
}

/// The measure of a spacing: lines, or points.
fn measure(spacing: LineSpacing) -> f64 {
    match spacing {
        LineSpacing::Multiple { percent } => f64::from(percent) / 100.0,
        LineSpacing::AtLeast(points)
        | LineSpacing::Exactly(points)
        | LineSpacing::Between(points) => points.to_pt(),
    }
}

/// The spacing of another kind, as Pages 16.0 starts it (D-206): the kinds
/// in points keep the points of each other, and lines of text of a font size
/// become points and back, in tenths of a line and in whole points.
fn converted(spacing: LineSpacing, kind: Kind, font_size: f64) -> LineSpacing {
    let natural = (font_size * NATURAL).round().max(1.0);
    let measure = measure(spacing);
    kind.spacing(match (Kind::of(spacing), kind) {
        (Kind::Lines, Kind::Lines) => measure,
        (Kind::Lines, _) => (measure * natural).round().max(1.0),
        (_, Kind::Lines) => ((measure / natural * 10.0).round() / 10.0).clamp(0.5, 10.0),
        _ => measure,
    })
}

/// The two rows.
pub struct LineSpacingRows {
    kind: rows::ComboRow,
    measure: rows::SpinRow,
    /// The spacing and the font size shown, which another kind starts from.
    shown: Cell<(LineSpacing, f64)>,
    updating: Cell<bool>,
}

impl LineSpacingRows {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let kind = combo(&tr("Line Spacing"), &Kind::ALL.map(Kind::name));
        let measure = rows::SpinRow::with_range(0.5, 10.0, 0.1);
        measure.set_title(&tr("Spacing Between Lines"));
        let this = Rc::new(Self {
            kind,
            measure,
            shown: Cell::new((LineSpacing::SINGLE, 0.0)),
            updating: Cell::new(false),
        });
        this.measure_in(Kind::Lines);
        let set = {
            let weak = Rc::downgrade(&this);
            move |spacing: &dyn Fn(&Self, Kind) -> LineSpacing| {
                let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                    return;
                };
                let kind = Kind::ALL[(this.kind.selected() as usize).min(Kind::ALL.len() - 1)];
                let spacing = spacing(&this, kind);
                if let Some(editor) = editor() {
                    editor.set_paragraph_attrs(
                        "Line Spacing",
                        &ParaAttrs {
                            line_spacing: Some(spacing),
                            ..ParaAttrs::default()
                        },
                    );
                }
            }
        };
        let changed = set.clone();
        this.kind.connect_selected_notify(move |_| {
            changed(&|this, kind| {
                let (spacing, font_size) = this.shown.get();
                converted(spacing, kind, font_size)
            });
        });
        this.measure
            .connect_value_notify(move |row| set(&|_, kind| kind.spacing(row.value())));
        this
    }

    /// The rows, to put in the Spacing group.
    pub fn rows(&self) -> [&dyn rows::Row; 2] {
        [&self.kind, &self.measure]
    }

    /// Makes the measure one of lines or of points.
    fn measure_in(&self, kind: Kind) {
        let (lower, upper, step, digits) = match kind {
            Kind::Lines => (0.5, 10.0, 0.1, 1),
            _ => (1.0, MOST_POINTS, 1.0, 0),
        };
        let adjustment = self.measure.adjustment();
        adjustment.set_lower(lower);
        adjustment.set_upper(upper);
        adjustment.set_step_increment(step);
        self.measure.set_digits(digits);
        if kind == Kind::Lines {
            self.measure.set_subtitle(&tr("Lines"));
            self.measure.set_tooltip_text(None);
        } else {
            self.measure.set_unit(rows::Unit::Points, &tr("Points"));
        }
    }

    /// Shows the spacing at the selection.
    pub fn show(&self, format: &Format) {
        self.updating.set(true);
        let spacing = format.paragraph.line_spacing;
        let kind = Kind::of(spacing);
        self.shown
            .set((spacing, format.character.font_size.to_pt()));
        self.kind
            .set_selected(Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0) as u32);
        self.measure_in(kind);
        rows::set_value(&self.measure, measure(spacing));
        let of = |paragraph: &ParaFormat| paragraph.line_spacing;
        self.kind
            .set_different(format.paragraphs_differ(|t| Kind::of(of(&t.paragraph))));
        self.measure
            .set_different(format.paragraphs_differ(|t| of(&t.paragraph)));
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B-125-text-panes AC-4.
    #[test]
    fn fmt_14_another_kind_of_spacing_starts_from_the_one_before() {
        let points = Length::from_points;
        // As read in Pages 16.0 with text of 11 points: a line is 13 points.
        let lines = |percent| LineSpacing::Multiple { percent };
        let (one, thirteen) = (lines(100), points(13));
        assert_eq!(
            converted(one, Kind::AtLeast, 11.0),
            LineSpacing::AtLeast(thirteen)
        );
        assert_eq!(
            converted(LineSpacing::AtLeast(thirteen), Kind::Between, 11.0),
            LineSpacing::Between(thirteen)
        );
        let thirty = LineSpacing::Exactly(points(30));
        assert_eq!(converted(thirty, Kind::Lines, 11.0), lines(230));
        assert_eq!(
            converted(lines(230), Kind::AtLeast, 11.0),
            LineSpacing::AtLeast(points(30))
        );
        // 1.5 lines of 10 points are 18 points.
        let lines = lines(150);
        for (kind, spacing) in [
            (Kind::Lines, lines),
            (Kind::AtLeast, LineSpacing::AtLeast(points(18))),
            (Kind::Exactly, LineSpacing::Exactly(points(18))),
            (Kind::Between, LineSpacing::Between(points(18))),
        ] {
            assert_eq!(converted(lines, kind, 10.0), spacing);
            assert_eq!(converted(spacing, Kind::Lines, 10.0), lines);
            assert_eq!(kind.spacing(measure(spacing)), spacing);
        }
    }
    /// B-125-text-panes AC-4 (T140, S088): the rows set each kind and its
    /// measure, on the text being edited and on that of a selected box.
    #[test]
    fn fmt_14_the_rows_set_the_kinds_of_line_spacing() {
        crate::with_gtk(|| {
            crate::editing::surfaces_test::with_words("One\nTwo", |editor, surface, id| {
                editor.set_character_attrs(
                    "Font Size",
                    &desk_model::CharAttrs {
                        font_size: Some(Length::from_points(10)),
                        ..desk_model::CharAttrs::default()
                    },
                );
                let held = editor.clone();
                let rows = LineSpacingRows::new(Rc::new(move || Some(held.clone())));
                let spacing = || {
                    rows.show(&editor.format());
                    editor.format().paragraph.line_spacing
                };
                let points = Length::from_points;
                for selected in [false, true] {
                    if selected {
                        editor.leave_story(None);
                        editor.select_objects(vec![id]);
                    }
                    let start = LineSpacing::Multiple { percent: 150 };
                    editor.set_paragraph_attrs(
                        "Line Spacing",
                        &ParaAttrs {
                            line_spacing: Some(start),
                            ..ParaAttrs::default()
                        },
                    );
                    assert_eq!(spacing(), start, "on a {surface}");
                    assert_eq!((rows.kind.selected(), rows.measure.value()), (0, 1.5));
                    rows.kind.set_selected(1);
                    assert_eq!(spacing(), LineSpacing::AtLeast(points(18)));
                    assert_eq!(rows.measure.value(), 18.0);
                    rows.measure.set_value(24.0);
                    assert_eq!(spacing(), LineSpacing::AtLeast(points(24)));
                    rows.kind.set_selected(2);
                    assert_eq!(spacing(), LineSpacing::Exactly(points(24)));
                    rows.kind.set_selected(3);
                    assert_eq!(spacing(), LineSpacing::Between(points(24)));
                    rows.kind.set_selected(0);
                    assert_eq!(spacing(), LineSpacing::DOUBLE, "on a {surface}");
                }
            });
        });
    }
}

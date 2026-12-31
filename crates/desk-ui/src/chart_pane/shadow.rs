// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of the shadow of a chart, or of a part of one: none, one for each
//! mark or one for all of them, and its look.

use std::rc::Rc;

use adw::prelude::*;
use desk_model::Length;
use desk_model::chart::Chart;
use desk_model::table::{Rgba, Shadow};

use super::controls::Controls;
use crate::fill_rows::{color_row, combo, say_different, spin};
use crate::formatting::{from_gdk, to_gdk};
use crate::i18n::{n_, tr};
use crate::rows;

/// What casts a shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cast {
    /// Nothing.
    None,
    /// Each mark its own.
    Each,
    /// All the marks one together.
    Group,
}

/// The change that a new number of a row makes.
type ChangeTo = fn(f64) -> Change;

/// A change of one of the rows.
#[derive(Clone, Copy)]
pub(super) enum Change {
    Cast(Cast),
    Color(Rgba),
    Angle(i32),
    Offset(Length),
    Blur(Length),
    Opacity(u8),
}

impl Change {
    /// Changes the look of a shadow; what casts it is not of the look.
    pub(super) fn of(self, look: &mut Shadow) {
        match self {
            Self::Cast(_) => {}
            Self::Color(color) => look.color = color,
            Self::Angle(angle) => look.angle = angle,
            Self::Offset(offset) => look.offset = offset,
            Self::Blur(blur) => look.blur = blur,
            Self::Opacity(opacity) => look.opacity = opacity,
        }
    }
}

/// What the rows show.
pub(super) struct Shown {
    pub(super) cast: Cast,
    /// Whether the marks can cast one shadow together.
    pub(super) together: bool,
    pub(super) look: Shadow,
    /// Whether the parts that the rows are of have different shadows.
    pub(super) differs: bool,
}

/// Puts the rows of a shadow in a group. They stay as they are for a chart
/// that has none to show.
pub(super) fn add_rows(
    controls: &Rc<Controls>,
    group: &rows::Group,
    get: impl Fn(&Chart) -> Option<Shown> + 'static,
    set: impl Fn(&mut Chart, Change) + 'static,
) {
    let on = rows::SwitchRow::builder().title(tr("Shadow")).build();
    let casts = [n_("No Shadow"), n_("Individual"), n_("Group")].map(tr);
    let cast = combo(&tr("Shadow"), &casts);
    let (color, color_button, _) = color_row(&tr("Shadow Color"));
    let angle = spin(&tr("Shadow Angle"), 0.0, 359.0, 1.0);
    angle.set_unit(rows::Unit::Degrees, &tr("Degrees, counterclockwise"));
    let offset = spin(&tr("Shadow Offset"), 0.0, 100.0, 1.0);
    offset.set_unit(rows::Unit::Points, &tr("Points"));
    let blur = spin(&tr("Shadow Blur"), 0.0, 100.0, 1.0);
    blur.set_unit(rows::Unit::Points, &tr("Points"));
    let opacity = spin(&tr("Shadow Opacity"), 0.0, 100.0, 1.0);
    opacity.set_unit(rows::Unit::Percent, &tr("Percent"));
    group.add(&on);
    group.add(&cast);
    group.add(&color);
    for row in [&angle, &offset, &blur, &opacity] {
        group.add(row);
    }

    let change = Rc::new(controls.changes("Shadow", set));
    let changed = change.clone();
    on.connect_active_notify(move |row| {
        let cast = if row.is_active() {
            Cast::Each
        } else {
            Cast::None
        };
        changed(Change::Cast(cast));
    });
    let changed = change.clone();
    cast.connect_selected_notify(move |row| {
        changed(Change::Cast(match row.selected() {
            1 => Cast::Each,
            2 => Cast::Group,
            _ => Cast::None,
        }));
    });
    let changed = change.clone();
    color_button.connect_rgba_notify(move |button| {
        changed(Change::Color(from_gdk(&button.rgba())));
    });
    let numbers: [(&rows::SpinRow, ChangeTo); 4] = [
        (&angle, |v| Change::Angle(v.round() as i32)),
        (&offset, |v| Change::Offset(Length::from_pt(v))),
        (&blur, |v| Change::Blur(Length::from_pt(v))),
        (&opacity, |v| Change::Opacity(v.round() as u8)),
    ];
    for (row, of) in numbers {
        let changed = change.clone();
        row.connect_value_notify(move |row| changed(of(row.value())));
    }

    controls.on_show(move |chart| {
        let Some(shown) = get(chart) else { return };
        on.set_visible(!shown.together);
        cast.set_visible(shown.together);
        let casts = shown.cast != Cast::None;
        if on.is_active() != casts {
            on.set_active(casts);
        }
        let at = match shown.cast {
            Cast::None => 0,
            Cast::Each => 1,
            Cast::Group => 2,
        };
        if cast.selected() != at {
            cast.set_selected(at);
        }
        color.set_visible(casts);
        for row in [&angle, &offset, &blur, &opacity] {
            row.set_visible(casts);
        }
        let look = shown.look;
        if color_button.rgba() != to_gdk(look.color) {
            color_button.set_rgba(&to_gdk(look.color));
        }
        say_different(&color, shown.differs);
        rows::set_value(&angle, f64::from(look.angle.rem_euclid(360)));
        rows::set_value(&offset, look.offset.to_pt());
        rows::set_value(&blur, look.blur.to_pt());
        rows::set_value(&opacity, f64::from(look.opacity));
    });
}

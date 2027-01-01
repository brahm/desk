// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The rows of the text of a chart, or of one of its parts (GRF-08, B-013,
//! T121).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use desk_model::FontWeight;
use desk_model::chart::{Chart, ChartKind, ChartPart, ChartText};

use super::axis_tab::name_of;
use super::controls::{Controls, Numbers};
use crate::editing::chart_series::drawn_series;
use crate::fill_rows::{color_row, combo};
use crate::fonts::{Face, face_name, family_faces, nearest_face};
use crate::formatting::{from_gdk, to_gdk};
use crate::i18n::{n_, tr};
use crate::rows;
use crate::table_pane::toggle;

pub(super) const NAME: &str = n_("Chart Font");

/// The largest size of the text of a chart, in points.
const MOST: f64 = 400.0;

/// The part whose text the rows show; none for no rows.
pub(super) type Part = Rc<dyn Fn(&Chart) -> Option<ChartPart>>;

/// What a part of a sort is called, by its own name when it has one.
fn named(sort: &str, name: &str) -> String {
    match name {
        "" => tr(sort),
        name => format!("{}: {name}", tr(sort)),
    }
}

/// What a part of a chart is called.
pub(crate) fn part_name(chart: &Chart, part: ChartPart) -> String {
    match part {
        ChartPart::Chart => tr("Whole Chart"),
        ChartPart::Title => tr("Title"),
        ChartPart::Legend => tr("Legend"),
        ChartPart::Axis(axis) => tr(name_of(chart, axis)),
        ChartPart::AxisName(axis) => {
            let name = match chart.values_on(axis) {
                Some(axis) => &axis.title,
                None => &chart.category_axis.title,
            };
            named("Axis Name", name.as_deref().unwrap_or_default())
        }
        ChartPart::Reference(axis, i) => {
            let lines = chart.values_on(axis).map(|axis| &axis.reference_lines);
            let line = lines.and_then(|lines| lines.get(i));
            named("Reference Line", line.map_or("", |line| &line.name))
        }
        ChartPart::Summary => tr("Summary Labels"),
        ChartPart::Series(s) => chart.series_name(s).to_owned(),
    }
}

/// The parts of a chart with a text of their own, and their names. A chart
/// with no axes lists none; a chart of points lists the series that it plots,
/// as its legend does.
fn parts(chart: &Chart) -> Vec<(ChartPart, String)> {
    let mut parts = vec![ChartPart::Chart, ChartPart::Title, ChartPart::Legend];
    for axis in chart.axes() {
        parts.push(ChartPart::Axis(*axis));
        let values = chart.values_on(*axis);
        let name = values.map_or(&chart.category_axis.title, |axis| &axis.title);
        // A radar draws no names of its axes.
        if name.is_some() && chart.kind != ChartKind::Radar {
            parts.push(ChartPart::AxisName(*axis));
        }
        let lines = values.map_or(0, |axis| axis.reference_lines.len());
        parts.extend((0..lines).map(|i| ChartPart::Reference(*axis, i)));
    }
    if chart.summary.is_some() && chart.kind.is_stacked() {
        parts.push(ChartPart::Summary);
    }
    parts.extend(drawn_series(chart).into_iter().map(ChartPart::Series));
    parts
        .into_iter()
        .map(|part| (part, part_name(chart, part)))
        .collect()
}

/// Chart Font of the Chart tab: the text of the whole chart, or of the part
/// that a list chooses.
pub(super) fn chart_font(controls: &Rc<Controls>) -> rows::Group {
    let group = rows::Group::builder().title(tr(NAME)).build();
    let which = combo(&tr("Text Of"), &[]);
    let chosen = Rc::new(Cell::new(ChartPart::Chart));
    let (own, shown) = (chosen.clone(), which.clone());
    controls.on_show(move |chart| {
        let (parts, names): (Vec<_>, Vec<_>) = parts(chart).into_iter().unzip();
        shown.set_names(&names);
        let at = parts.iter().position(|part| *part == own.get());
        // A part that is not there any more leaves the whole chart.
        let at = at.unwrap_or_default();
        own.set(parts[at]);
        shown.set_selected(at as u32);
    });
    let own = chosen.clone();
    let choose = controls.looks(move |chart, at: u32| {
        if let Some((part, _)) = parts(chart).get(at as usize) {
            own.set(*part);
        }
    });
    which.connect_selected_notify(move |row| choose(row.selected()));
    group.add(&which);

    let own = chosen.clone();
    let part: Part = Rc::new(move |_| Some(own.get()));
    font(controls, &group, &part);
    let reset = gtk::Button::builder()
        .label(tr("Use Chart Font"))
        .margin_top(12)
        .build();
    let own = chosen.clone();
    let clear = controls.changes(NAME, move |chart, ()| chart.clear_text(own.get()));
    reset.connect_clicked(move |_| clear(()));
    group.add(&reset);
    controls.on_show(move |chart| reset.set_visible(chart.has_own_text(chosen.get())));
    group
}

/// The font of a part: its family, its face, its size, its style and its
/// color.
pub(super) fn font(controls: &Rc<Controls>, group: &rows::Group, part: &Part) {
    family(controls, group, part);
    face(controls, group, part);
    let (of, to) = (part.clone(), part.clone());
    group.add(&controls.spin(
        n_("Size"),
        &Numbers {
            range: (1.0, MOST),
            step: 1.0,
            unit: Some((rows::Unit::Points, n_("Points"))),
        },
        NAME,
        move |chart| Some(f64::from(chart.text_of(of(chart)?).size) / 1000.0),
        // That of the whole chart scales those that the parts have.
        move |chart, size| {
            if let Some(part) = to(chart) {
                chart.set_text_size(part, (size * 1000.0).round() as u32);
            }
        },
    ));
    style(controls, group, part);

    let (color_row, color, _) = color_row(&tr("Text Color"));
    group.add(&color_row);
    let change = change_of(controls, part, |text, color| text.color = color);
    color.connect_rgba_notify(move |button| change(from_gdk(&button.rgba())));
    let of = part.clone();
    controls.on_show(move |chart| {
        let own = of(chart).map(|part| chart.text_of(part).color);
        color_row.set_visible(own.is_some());
        if let Some(own) = own.map(to_gdk).filter(|own| *own != color.rgba()) {
            color.set_rgba(&own);
        }
    });
}

/// The row that says the family, and opens the fonts to choose another.
fn family(controls: &Rc<Controls>, group: &rows::Group, part: &Part) {
    let (row, said) = rows::command_saying(&tr("Family"), "");
    said.set_ellipsize(gtk::pango::EllipsizeMode::End);
    said.set_max_width_chars(16);
    group.add(&row);
    let change = change_of(controls, part, |text, family: String| text.font = family);
    let (change, label) = (Rc::new(change), said.clone());
    row.connect_activated(move |row| {
        let shown = label.label();
        let mut families = row.pango_context().list_families().into_iter();
        let own = families.find(|family| family.name() == shown);
        let window = row.root().and_downcast::<gtk::Window>();
        let change = change.clone();
        gtk::FontDialog::builder()
            .title(tr("Family"))
            .build()
            .choose_family(
                window.as_ref(),
                own.as_ref(),
                gtk::gio::Cancellable::NONE,
                move |chosen| {
                    // Nothing is chosen when the dialog is closed.
                    if let Ok(chosen) = chosen {
                        change(chosen.name().to_string());
                    }
                },
            );
    });
    let of = part.clone();
    controls.on_show(move |chart| {
        let own = of(chart).map(|part| chart.text_of(part).font.as_str());
        row.set_visible(own.is_some());
        said.set_label(own.unwrap_or_default());
    });
}

/// What a control calls to change the text of a part.
fn change_of<T: Clone + 'static>(
    controls: &Rc<Controls>,
    part: &Part,
    set: fn(&mut ChartText, T),
) -> impl Fn(T) + 'static {
    let part = part.clone();
    controls.changes(NAME, move |chart, value: T| {
        if let Some(part) = part(chart) {
            chart.change_text(part, |text| set(text, value.clone()));
        }
    })
}

/// The weight and the slant of the text of a part. A title is bold until its
/// own text says otherwise.
fn face_of(chart: &Chart, part: ChartPart) -> Face {
    let text = chart.text_of(part);
    let weight = match part {
        ChartPart::Title => chart.title_face(),
        _ => text.face(),
    };
    (FontWeight::new(weight), text.italic)
}

/// The list of the faces of the family.
fn face(controls: &Rc<Controls>, group: &rows::Group, part: &Part) {
    let row = combo(&tr("Type"), &[]);
    group.add(&row);
    // The faces listed, and the family that has them.
    let faces: Rc<RefCell<(String, Vec<Face>)>> = Rc::default();
    let change = change_of(controls, part, |text, (weight, italic): Face| {
        text.set_face(weight.value());
        text.italic = italic;
    });
    let listed = faces.clone();
    row.connect_selected_notify(move |row| {
        let face = listed.borrow().1.get(row.selected() as usize).copied();
        if let Some(face) = face {
            change(face);
        }
    });
    let of = part.clone();
    controls.on_show(move |chart| {
        let part = of(chart);
        row.set_visible(part.is_some());
        let Some(part) = part else { return };
        let family = &chart.text_of(part).font;
        if faces.borrow().0 != *family {
            let own = family_faces(&row.pango_context(), family);
            let names: Vec<String> = own.iter().copied().map(face_name).collect();
            faces.replace((family.clone(), own));
            row.set_names(&names);
        }
        let at = nearest_face(&faces.borrow().1, face_of(chart, part));
        row.set_selected(at as u32);
    });
}

/// The buttons of bold, italic and the two lines.
fn style(controls: &Rc<Controls>, group: &rows::Group, part: &Part) {
    type Look = (
        &'static str,
        &'static str,
        fn(&Chart, ChartPart) -> bool,
        fn(&mut ChartText, bool),
    );
    let looks: [Look; 4] = [
        (
            "format-text-bold-symbolic",
            n_("Bold"),
            |chart, part| face_of(chart, part).0.is_bold(),
            |text, on| text.set_face(if on { 700 } else { 400 }),
        ),
        (
            "format-text-italic-symbolic",
            n_("Italic"),
            |chart, part| chart.text_of(part).italic,
            |text, on| text.italic = on,
        ),
        (
            "format-text-underline-symbolic",
            n_("Underline"),
            |chart, part| chart.text_of(part).underline,
            |text, on| text.underline = on,
        ),
        (
            "format-text-strikethrough-symbolic",
            n_("Strikethrough"),
            |chart, part| chart.text_of(part).strikethrough,
            |text, on| text.strikethrough = on,
        ),
    ];
    let row = rows::ActionRow::builder().title(tr("Style")).build();
    for (icon, name, get, set) in looks {
        let button = toggle(icon, name);
        row.add_suffix(&button);
        let change = change_of(controls, part, set);
        button.connect_toggled(move |button| change(button.is_active()));
        let of = part.clone();
        controls.on_show(move |chart| {
            button.set_active(of(chart).is_some_and(|part| get(chart, part)));
        });
    }
    group.add(&row);
    let of = part.clone();
    controls.on_show(move |chart| row.set_visible(of(chart).is_some()));
}

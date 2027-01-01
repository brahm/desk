// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The chart styles in the Inspector and in the window (T127, S133, W080,
//! C5-chart-styles).

use desk_model::chart::{ChartKind, SeriesFill};
use desk_model::table::Rgba;

use super::*;
use crate::editing::LooksOf;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The group for an editor.
fn group_of(editor: &TextEditor) -> ChartStylesGroup {
    let of = editor.clone();
    let group = ChartStylesGroup::new(Rc::new(move || Some(of.clone())));
    group.show(editor);
    group
}

fn title(group: &ChartStylesGroup, editor: &TextEditor) -> String {
    group.show(editor);
    group.name.title().into()
}

/// The style of the selected chart.
fn own(editor: &TextEditor) -> String {
    let (style, _) = editor.current_chart_style().unwrap();
    style.name.to_string()
}

#[test]
fn t127_s133_w080_the_style_of_a_chart_has_a_name() {
    // C5-chart-styles AC-9 and AC-12.
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_chart(ChartKind::Column);
            let group = group_of(editor);
            assert_eq!(title(&group, editor), "Blue (default)", "{surface}");
            changes(editor, "a style", || editor.apply_chart_style("Pastel"));
            assert_eq!(title(&group, editor), "Pastel");
            // A look of its own has an asterisk, and other data have not.
            editor.change_chart("Chart Data", |chart| chart.data.set(0, 0, Some(3.0)));
            assert_eq!(title(&group, editor), "Pastel");
            editor.change_chart("Corner Radius", |chart| chart.corner_radius = 20);
            assert_eq!(title(&group, editor), "Pastel*");
            editor.apply_chart_style("Pastel");
            assert_eq!(title(&group, editor), "Pastel");
            assert_eq!(editor.selected_chart().unwrap().corner_radius, 0);
        });
    });
}

#[test]
fn t127_s133_the_commands_of_the_chart_styles() {
    // C5-chart-styles AC-11, AC-13, AC-15 and AC-16.
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            editor.insert_chart(ChartKind::Column);
            let look = |chart: &mut desk_model::Chart| chart.styles_mut()[1].opacity = 40;
            editor.change_chart("Opacity", look);
            editor.create_chart_style(LooksOf::Shown);
            assert_eq!(editor.undo_name().as_deref(), Some("Create Chart Style"));
            assert_eq!(own(editor), "Chart Style 1", "{surface}");
            let made = editor.chart_styles().pop().unwrap();
            assert_eq!(made.name.as_ref(), "Chart Style 1");
            // Only the looks of the two series were taken.
            let mut chart = desk_model::Chart::new(ChartKind::Column);
            for at in 2..6 {
                chart.data.insert_row(at, String::new());
            }
            made.apply_to(&mut chart);
            assert_eq!([1, 5].map(|s| chart.style(s).opacity), [40, 40]);

            let change = |chart: &mut desk_model::Chart| chart.corner_radius = 30;
            editor.change_chart("Corner Radius", change);
            editor.redefine_chart_style("Green", LooksOf::All);
            assert_eq!(editor.undo_name().as_deref(), Some("Update Style"));
            assert_eq!(own(editor), "Green");
            assert!(!editor.current_chart_style().unwrap().1);
            // Another chart takes it by a click.
            editor.insert_chart(ChartKind::Pie);
            editor.apply_chart_style("Green");
            assert_eq!(editor.selected_chart().unwrap().corner_radius, 30);

            editor.move_chart_style("Green", 0);
            assert_eq!(editor.chart_styles()[0].name.as_ref(), "Green");
            editor.delete_chart_style("Green");
            assert_eq!(editor.chart_styles().len(), 12);
            assert_eq!(editor.selected_chart().unwrap().corner_radius, 30);
            editor.undo();
            assert_eq!(own(editor), "Green");
        });
    });
}

#[test]
fn t127_s133_a_style_takes_the_colors_of_an_image() {
    // C5-chart-styles AC-17. NS-1729.
    crate::with_gtk(|| {
        let paint = |inside: &str| {
            let svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='90' height='90'>{inside}</svg>"
            );
            Picture::from_svg(svg.into_bytes(), 90.0, 90.0).unwrap()
        };
        let two = paint(
            "<rect width='90' height='90' fill='#1ea03c'/><rect width='90' height='30' fill='#c01c28'/>",
        );
        let nothing = paint("");
        on_every_surface(move |editor, surface| {
            editor.insert_chart(ChartKind::Column);
            editor.change_chart("Corner Radius", |chart| chart.corner_radius = 30);
            editor.redefine_chart_style("Blue", LooksOf::All);
            assert!(!editor.chart_style_from_image("Blue", &nothing));
            assert!(!editor.chart_style_from_image("None", &two));
            assert_eq!(editor.chart_styles().len(), 12);
            assert!(editor.chart_style_from_image("Blue", &two), "{surface}");
            let made = editor.chart_styles().pop().unwrap();
            let green = SeriesFill::Color(Rgba::rgb(0x1e, 0xa0, 0x3c));
            let red = SeriesFill::Color(Rgba::rgb(0xc0, 0x1c, 0x28));
            assert_eq!([0, 1].map(|n| made.look.fill(n).clone()), [green, red]);
            let six: Vec<_> = (0..6).map(|n| made.look.fill(n).clone()).collect();
            assert!((1..6).all(|n| !six[..n].contains(&six[n])), "{six:?}");
            // The rest of the look is that of the style it was made from, and the
            // chart stays as it was.
            assert_eq!(own(editor), "Blue");
            editor.apply_chart_style(&made.name);
            assert_eq!(editor.selected_chart().unwrap().corner_radius, 30);
        });
    });
}

#[test]
fn t127_s133_the_samples_and_the_menus_of_the_styles() {
    // C5-chart-styles AC-10 and AC-14.
    crate::with_gtk(|| {
        on_every_surface(|editor, _| {
            editor.insert_chart(ChartKind::Donut);
            let of = ChartType::of(&editor.selected_chart().unwrap());
            let styles = editor.chart_styles();
            let sample = Sample {
                style: styles[1].clone(),
                of,
            };
            let button = sample.button();
            assert_eq!(button.tooltip_text().as_deref(), Some("Green"));
            assert_eq!(button.action_name().as_deref(), Some("win.chart-style"));
            let target = button.action_target_value().unwrap();
            assert_eq!(target.str(), Some("Green"));
            let menu = one_style_menu(&target);
            let actions = (0..menu.n_items()).map(|at| {
                let value = |name| menu.item_attribute_value(at, name, None).unwrap();
                assert_eq!(value("target").str(), Some("Green"));
                value("action").str().unwrap().to_owned()
            });
            assert_eq!(
                actions.collect::<Vec<_>>(),
                [
                    "win.apply-one-chart-style",
                    "win.redefine-one-chart-style",
                    "win.image-one-chart-style",
                    "win.delete-one-chart-style",
                ]
            );
        });
        assert_eq!(commands_menu().n_items(), 4);
    });
}

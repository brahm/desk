// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Style tab of a series and of a slice, on the three surfaces
//! (C5-chart-panes).

use adw::prelude::*;
use desk_model::Fill;
use desk_model::chart::{Chart, ChartKind, Collection, RadarStyle, SeriesFill, SeriesKind};
use desk_model::table::Rgba;

use super::pane_test::{Pane, chart, choose, control, descendants, find, spin, switch, titles};
use crate::editing::TextEditor;
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The first color of the palette.
const PICKED: Rgba = Rgba::rgb(0x99, 0xc1, 0xf1);

/// The first series that a chart draws: one of points has those of its values
/// of y.
fn first(kind: ChartKind) -> usize {
    usize::from(kind.has_x_values())
}

/// The Style tab of the first series of a new chart of a kind.
fn panes(editor: &TextEditor, kind: ChartKind, set: impl Fn(&mut Chart) + 'static) -> Pane {
    let pane = Pane::new(editor, 4, kind, set);
    assert!(titles(&pane).is_empty(), "{kind:?}: no series is chosen");
    pane.choose_one(editor, first(kind));
    pane
}

/// Picks the first color of the palette that the button of a row opens.
fn color(pane: &Pane, title: &str) {
    let palette = control::<gtk::MenuButton>(pane, title).popover().unwrap();
    let mut all = descendants(palette.upcast_ref()).into_iter();
    let first = all.find_map(|part| part.downcast::<gtk::Button>().ok());
    first.unwrap().emit_clicked();
}

/// C5-chart-panes AC-37, AC-38, AC-39, AC-42. T126, S132.
#[test]
fn t126_a_series_has_a_fill_an_outline_and_a_shadow_of_its_own() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let more = match surface {
                "page" => &[ChartKind::Area, ChartKind::Bubble][..],
                "sheet" => &[ChartKind::Pie],
                _ => &[ChartKind::Donut],
            };
            for kind in [&[ChartKind::Column], more].concat() {
                // A gradient, which the rows show as one of an object.
                let pane = panes(editor, kind, |chart| {
                    chart.set_fills(&[0, 1].map(|n| Collection::Gradients.fill(n)));
                });
                let (s, what) = (
                    first(kind),
                    format!("a series of a {kind:?} on a {surface}"),
                );
                let fill = || chart(editor).style(s).fill;
                let others = || {
                    let mut all = chart(editor).styles_mut().to_vec();
                    all.remove(s);
                    all
                };
                let before = others();
                let gradient = ["Fill", "Fill Color", "Gradient End Color"];
                assert_eq!(titles(&pane)[..3], gradient, "{what}");
                changes(editor, &what, || color(&pane, "Fill Color"));
                let own = fill().as_fill();
                assert!(matches!(
                    own,
                    Some(Fill::Gradient {
                        from: PICKED,
                        angle: 27_000,
                        ..
                    })
                ));
                changes(editor, &what, || choose(&pane, "Fill", 1));
                assert_eq!(fill(), SeriesFill::Color(PICKED), "{what}");
                changes(editor, &what, || {
                    control::<gtk::Scale>(&pane, "Opacity").set_value(40.0);
                });
                assert_eq!(chart(editor).style(s).opacity, 40, "{what}");
                changes(editor, &what, || choose(&pane, "Fill", 0));
                assert_eq!(fill().as_fill(), None, "{what}");

                // The slices and the bubbles have a white outline at first.
                let stroke = || control::<gtk::DropDown>(&pane, "Stroke").selected();
                let line = || chart(editor).outline(&chart(editor).style(s));
                assert_eq!(stroke() == 3, line().is_none(), "{what}");
                changes(editor, &what, || choose(&pane, "Stroke", 1));
                changes(editor, &what, || color(&pane, "Stroke Color"));
                changes(editor, &what, || spin(&pane, "Stroke Width", 3.0));
                let own = line().unwrap();
                assert_eq!((own.width, own.color), (3_000, PICKED), "{what}");
                changes(editor, &what, || choose(&pane, "Stroke", 3));
                assert!(find(&pane, "Stroke Width").is_none(), "{what}");

                editor.change_chart("Fill", move |chart| {
                    chart.styles_mut()[s].fill = SeriesFill::Color(PICKED);
                    (chart.group_shadow, chart.pie.group_shadow) = (true, true);
                });
                pane.show(editor);
                changes(editor, &what, || switch(&pane, "Shadow", true));
                changes(editor, &what, || spin(&pane, "Shadow Offset", 9.0));
                assert!(!chart(editor).casts_one_shadow(), "{what}");
                assert_eq!(others(), before, "{what}");
            }
        });
    });
}

/// C5-chart-panes AC-40, AC-41. T126, S132.
#[test]
fn t126_s132_a_line_has_symbols_and_a_line_of_its_own() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for kind in [ChartKind::Line, ChartKind::Scatter, ChartKind::Radar] {
                let pane = panes(editor, kind, |chart| {
                    chart.radar.style = RadarStyle::Line;
                    chart.styles_mut()[1].connect = true;
                });
                let (s, what) = (
                    first(kind),
                    format!("a series of a {kind:?} on a {surface}"),
                );
                let style = || chart(editor).style(s);
                changes(editor, &what, || choose(&pane, "Data Symbol", 5));
                changes(editor, &what, || spin(&pane, "Symbol Size", 12.0));
                // Its fill is the color of the line, until it has one.
                assert_eq!(style().symbol_fill, None);
                changes(editor, &what, || choose(&pane, "Symbol Fill", 1));
                changes(editor, &what, || color(&pane, "Fill Color"));
                assert_eq!(
                    style().symbol_fill,
                    Some(SeriesFill::Color(PICKED)),
                    "{what}"
                );
                let kinds = control::<gtk::DropDown>(&pane, "Symbol Fill").model();
                let nothing = kinds.unwrap().n_items() - 1;
                changes(editor, &what, || choose(&pane, "Symbol Fill", nothing));
                assert_eq!(style().symbol_fill, Some(SeriesFill::from(None)));
                assert!(find(&pane, "Fill Color").is_none(), "{what}");
                changes(editor, &what, || choose(&pane, "Symbol Fill", 0));
                assert_eq!(style().symbol_fill, None);
                changes(editor, &what, || color(&pane, "Symbol Stroke Color"));
                changes(editor, &what, || choose(&pane, "Symbol Stroke", 3));
                assert_eq!(style().symbol_stroke, None);

                let line = || chart(editor).line(&style());
                let curved = if kind == ChartKind::Scatter { 2 } else { 1 };
                changes(editor, &what, || choose(&pane, "Connection Lines", curved));
                changes(editor, &what, || color(&pane, "Line Color"));
                changes(editor, &what, || spin(&pane, "Line Width", 5.0));
                changes(editor, &what, || choose(&pane, "Line", 1));
                let was = line().unwrap();
                assert_eq!((was.width, was.color), (5_000, PICKED), "{what}");
                changes(editor, &what, || choose(&pane, "Line", 3));
                assert_eq!(line(), None, "{what}");
                assert!(find(&pane, "Line Width").is_none(), "{what}");
                match kind {
                    // Its own row brings the line back.
                    ChartKind::Scatter => {
                        assert!(find(&pane, "Line").is_none());
                        changes(editor, &what, || choose(&pane, "Connection Lines", 1));
                    }
                    _ => changes(editor, &what, || choose(&pane, "Line", 1)),
                }
                assert_eq!(line(), Some(was), "{what}");
                changes(editor, &what, || switch(&pane, "Shadow", true));
            }
        });
    });
}

/// C5-chart-panes AC-37 to AC-42. T126, T129.
#[test]
fn t126_each_kind_has_the_rows_of_what_it_draws() {
    crate::with_gtk(|| {
        const FILL: [&str; 3] = ["Fill", "Fill Color", "Opacity"];
        const SYMBOL: [&str; 7] = [
            "Data Symbol",
            "Symbol Size",
            "Symbol Fill",
            "Saved Fills",
            "Symbol Stroke",
            "Symbol Stroke Color",
            "Symbol Stroke Width",
        ];
        const LINE: [&str; 4] = ["Connection Lines", "Line", "Line Color", "Line Width"];
        // The rows are the same on each surface.
        on_every_surface(|editor, surface| {
            if surface != "page" {
                return;
            }
            let rows = |kind, set: fn(&mut Chart)| titles(&panes(editor, kind, set));
            fn all(parts: &[&[&'static str]]) -> Vec<&'static str> {
                parts.concat()
            }
            let bar = all(&[&FILL, &["Stroke", "Shadow"]]);
            let line = all(&[&SYMBOL, &LINE, &["Shadow"]]);
            assert_eq!(rows(ChartKind::StackedBar, |_| {}), bar, "{surface}");
            assert_eq!(rows(ChartKind::Line, |_| {}), line, "{surface}");
            // In a mixed chart, those of what the series is drawn as.
            assert_eq!(rows(ChartKind::Mixed, |_| {}), bar, "{surface}");
            let lines = |chart: &mut Chart| chart.styles_mut()[0].kind = SeriesKind::Line;
            assert_eq!(rows(ChartKind::Mixed, lines), line, "{surface}");
            // An area can have marks, and a radar has what its style says.
            let area = all(&[&FILL, &["Stroke", "Data Symbol", "Shadow"]]);
            assert_eq!(rows(ChartKind::Area, |_| {}), area, "{surface}");
            let radar = |style| move |chart: &mut Chart| chart.radar.style = style;
            let of = |style| titles(&panes(editor, ChartKind::Radar, radar(style)));
            assert_eq!(of(RadarStyle::Area), all(&[&FILL, &SYMBOL, &["Shadow"]]));
            assert_eq!(of(RadarStyle::Line), line);
            assert_eq!(of(RadarStyle::AreaAndLine), all(&[&FILL, &line]));
            // In 3D there is the fill, and an outline only to take it away.
            for kind in [ChartKind::Column, ChartKind::Line, ChartKind::Area] {
                let deep = |chart: &mut Chart| chart.three_d = true;
                assert_eq!(rows(kind, deep), all(&[&FILL, &["Shadow"]]), "{kind:?}");
            }
            assert_eq!(
                rows(ChartKind::Pie, |chart| chart.three_d = true)[..3],
                FILL
            );
            // The points of an interactive chart are not joined.
            let points = rows(ChartKind::Scatter, |_| {});
            assert_eq!(points, all(&[&SYMBOL, &LINE[..1], &["Shadow"]]));
            let moving = |chart: &mut Chart| chart.interactive = Some(Default::default());
            assert_eq!(
                rows(ChartKind::Scatter, moving),
                all(&[&SYMBOL, &["Shadow"]])
            );
        });
    });
}

/// C5-chart-panes AC-53. T126, S132.
#[test]
fn t126_s132_a_change_goes_to_each_of_the_series_chosen() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = panes(editor, ChartKind::Column, |chart| {
                chart.styles_mut()[0].opacity = 50;
            });
            editor.choose_series(vec![0, 1]);
            pane.show(editor);
            let scale = control::<gtk::Scale>(&pane, "Opacity");
            assert_eq!(scale.value(), 50.0, "{surface}: that of the first");
            changes(editor, surface, || scale.set_value(30.0));
            let opacity = |s: usize| chart(editor).style(s).opacity;
            assert_eq!([opacity(0), opacity(1)], [30, 30], "{surface}");
            changes(editor, surface, || choose(&pane, "Fill", 0));
            let fill = |s: usize| chart(editor).style(s).fill.as_fill();
            assert_eq!([fill(0), fill(1)], [None, None], "{surface}");

            // The others keep their look.
            editor.choose_series(vec![1]);
            pane.show(editor);
            changes(editor, surface, || choose(&pane, "Fill", 1));
            assert_eq!(fill(0), None, "{surface}");
            assert!(fill(1).is_some(), "{surface}");
        });
    });
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tabs of the title and of the legend of a chart, on the three surfaces
//! (T121, C5-chart-panes AC-59 and AC-60).

use desk_model::Fill;
use desk_model::chart::{ChartKind, ChartPart, Element};
use desk_model::table::HAlign;

use super::pane_test::{
    LEGEND, LEGEND_PLACE, Pane, TITLE, chart, choose, spin, switch, titles, toggle,
};
use crate::editing::surfaces_test::{changes, on_every_surface};

#[test]
fn t121_the_title_has_an_alignment_a_font_a_background_and_a_shadow() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, TITLE, ChartKind::Column, |chart| {
                chart.title = Some("Sales".into());
            });
            let rows = [
                "Alignment",
                "Family",
                "Type",
                "Size",
                "Style",
                "Text Color",
                "Fill",
                "Shadow",
            ];
            assert_eq!(titles(&pane), rows, "{surface}");
            for (at, align) in [(0, HAlign::Left), (2, HAlign::Right), (1, HAlign::Center)] {
                changes(editor, surface, || toggle(&pane, "Alignment", at));
                assert_eq!(chart(editor).title_align, align, "{surface}");
            }
            changes(editor, surface, || spin(&pane, "Size", 30.0));
            changes(editor, surface, || choose(&pane, "Fill", 1));
            changes(editor, surface, || switch(&pane, "Shadow", true));
            let chart = chart(editor);
            let title = chart.text_of(ChartPart::Title);
            assert_eq!((title.size, title.shadow.is_some()), (30_000, true));
            assert!(matches!(title.background, Some(Fill::Color(_))));
            assert_eq!(chart.title_face(), 700, "{surface}: still bold");
            assert!(chart.text_of(ChartPart::Legend).shadow.is_none());
        });
    });
}

#[test]
fn t121_the_legend_has_a_look_and_a_place() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, LEGEND, ChartKind::Column, |_| {});
            let rows = [
                "Family",
                "Type",
                "Size",
                "Style",
                "Text Color",
                "Fill",
                "Fill",
                "Stroke",
                "Shadow",
            ];
            assert_eq!(titles(&pane), rows, "{surface}");
            changes(editor, surface, || switch(&pane, "Shadow", true));
            changes(editor, surface, || choose(&pane, "Stroke", 0));
            changes(editor, surface, || choose(&pane, "Fill", 1));
            let look = chart(editor).legend_look;
            assert!(look.shadow.is_some() && look.stroke.is_some(), "{surface}");
            let behind = chart(editor).text_of(ChartPart::Legend).background.clone();
            assert!(behind.is_some() && look.fill.is_none(), "{surface}");
        });
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, LEGEND_PLACE, ChartKind::Column, |_| {});
            editor.choose_elements(&[Element::Legend]);
            pane.show(editor);
            assert_eq!(titles(&pane), ["Width", "X", "Y"], "{surface}");
            let points = crate::preferences::get().units.points();
            for (at, title, value) in [(1, "X", 40.0), (2, "Y", 100.0), (0, "Width", 200.0)] {
                changes(editor, surface, || spin(&pane, title, value / points));
                let (x, y, w, _) = editor.legend().unwrap().frame;
                let now = f64::from([w, x, y][at]);
                // As close as the digits of the row go.
                assert!((now - value).abs() < 0.5, "{surface}: {title} {now}");
            }
        });
    });
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tab of the error bars, of the trendline or of the reference line
//! chosen in a chart, on the three surfaces (T124, T125, C5-chart-panes
//! AC-65).

use desk_model::LineEnd;
use desk_model::chart::{AxisId, Chart, ChartKind, ChartLine, Element, ErrorAmount, ErrorBars};
use desk_model::chart::{ReferenceKind, ReferenceLine, TrendKind, Trendline};
use desk_model::table::LineStyle;

use super::pane_test::{BARS, LINE, Pane, chart, choose, spin, switch, titles};
use crate::editing::surfaces_test::{changes, on_every_surface};

/// A scatter chart with a line of each sort.
fn rule(chart: &mut Chart) {
    let s = chart.point_series()[0].y;
    let style = &mut chart.styles_mut()[s];
    style.errors = Some(ErrorBars::new(ErrorAmount::Percent(
        desk_model::table::Num(20.0),
    )));
    style.x_errors = style.errors.clone();
    style.trend = Some(Trendline::new(TrendKind::Linear));
    chart.value_axis.reference_lines = vec![ReferenceLine {
        kind: ReferenceKind::Average,
        name: String::new(),
        show_name: false,
        show_value: false,
        line: ChartLine::REFERENCE,
        text: None,
    }];
}

#[test]
fn t124_t125_the_line_chosen_changes_alone() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            for tab in [BARS, LINE] {
                let pane = Pane::new(editor, tab, ChartKind::Scatter, rule);
                let s = chart(editor).point_series()[0].y;
                let all = [
                    Element::ErrorBars(s, false),
                    Element::ErrorBars(s, true),
                    Element::Trendline(s),
                    Element::Reference(AxisId::Value, 0),
                ];
                let name = if tab == BARS { "Line" } else { "Stroke" };
                let rows = [
                    name.into(),
                    format!("{name} Color"),
                    format!("{name} Width"),
                ];
                let (bars, others) = all.split_at(2);
                for part in if tab == BARS { bars } else { others } {
                    let said = format!("{surface}: {part:?}");
                    let choose_again = || {
                        editor.choose_elements(&[*part]);
                        pane.show(editor);
                    };
                    let before = chart(editor);
                    choose_again();
                    let mut shown = titles(&pane);
                    if tab == BARS {
                        assert_eq!(shown.remove(0), "Ends", "{said}");
                        let at = LineEnd::ALL.iter().position(|end| *end == LineEnd::Circle);
                        changes(editor, surface, || {
                            choose(&pane, "Ends", at.unwrap() as u32)
                        });
                        let ends = chart(editor).error_bars(*part).unwrap().ends;
                        assert_eq!(ends, LineEnd::Circle, "{said}");
                        choose_again();
                    }
                    assert_eq!(shown[..3], rows, "{said}");
                    assert_eq!(shown[3..], ["Shadow"], "{said}");
                    // The line cannot go away here.
                    changes(editor, surface, || choose(&pane, name, 1));
                    choose_again();
                    changes(editor, surface, || spin(&pane, &rows[2], 3.0));
                    choose_again();
                    changes(editor, surface, || switch(&pane, "Shadow", true));
                    choose_again();
                    changes(editor, surface, || spin(&pane, "Shadow Offset", 9.0));

                    let now = chart(editor);
                    let line = now.line_of(*part).unwrap();
                    assert_eq!(line.line.width, 3_000, "{said}");
                    assert_ne!(line.line.style, LineStyle::Solid, "{said}");
                    assert_eq!(line.shadow.unwrap().offset.to_pt(), 9.0, "{said}");
                    for other in all.iter().filter(|other| *other != part) {
                        let same = now.line_of(*other) == before.line_of(*other);
                        assert!(same, "{said} changed {other:?}");
                    }
                }
                editor.delete_objects();
            }
        });
    });
}

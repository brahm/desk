// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A fill dropped on a series of a chart, on a page, on a sheet and on a slide
//! (T126, GRF-11, C5-chart-panes AC-66).

use desk_model::chart::{ChartKind, Collection};

use super::chart_fills::DraggedFill;
use super::chart_series_test::{chart, in_window, place, put};
use super::surfaces_test::on_every_surface;

#[test]
fn t126_grf_11_a_fill_dropped_on_a_series_is_of_it_alone() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            // The bubbles are the first drawn, and have the look of the column
            // of their values, the second.
            for (kind, drawn, s) in [
                (ChartKind::Column, 1, 1),
                (ChartKind::Pie, 0, 0),
                (ChartKind::Bubble, 0, 1),
            ] {
                let said = format!("{surface}: {kind:?}");
                let id = put(editor, kind);
                let (page, at) = place(editor, id, drawn);
                let (x, y) = in_window(editor, page, at);
                let fill = DraggedFill(Collection::Gray.fill(3));
                let before = editor.document();
                assert!(editor.drop_fill(&fill, x, y), "{said}");
                assert_eq!(chart(editor).style(s).fill, fill.0, "{said}");
                assert_ne!(chart(editor).style(1 - s).fill, fill.0, "{said}");
                editor.undo();
                assert_eq!(editor.document(), before, "{said}");

                // The corner of the chart shows no series.
                let frame = editor.object_by_id(id).frame;
                let corner = (frame.x.to_pt() as f32 + 1.0, frame.y.to_pt() as f32 + 1.0);
                let (left, top) = in_window(editor, page, corner);
                assert!(!editor.drop_fill(&fill, left, top), "{said}");
                editor.lock_objects(true);
                assert!(!editor.drop_fill(&fill, x, y), "{said}");
                assert_ne!(chart(editor).style(s).fill, fill.0, "{said}");
                editor.lock_objects(false);
                editor.delete_objects();
            }
        });
    });
}

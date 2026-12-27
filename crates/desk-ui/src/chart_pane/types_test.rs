// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The types of chart, in the Chart button, in the row Chart Type and in
//! Insert > Chart (C5-chart-panes).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind, DataSetName};
use gtk::{cairo, gio};

use super::pane_test::{Pane, chart, choose, control, descendants, pages, until};
use crate::chart_types::{ChartType, Form, menu, new_charts};
use crate::editing::surfaces_test::{changes, on_every_surface};

/// The names of the types in a grid.
fn names(page: &gtk::FlowBox) -> Vec<String> {
    let child = |at| page.child_at_index(at);
    (0..)
        .map_while(child)
        .map(|of| of.tooltip_text().unwrap().into())
        .collect()
}

/// C5-chart-panes AC-46. T116, S129, S130: Insert > Chart has the 26 types of
/// iWork 16.0, and each makes a chart of its own.
#[test]
fn t116_s129_s130_the_menu_has_the_26_types() {
    let menu = menu();
    let mut all = Vec::new();
    let mut counts = Vec::new();
    for at in 0..menu.n_items() {
        let types = menu.item_link(at, gio::MENU_LINK_SECTION).unwrap();
        counts.push(types.n_items());
        for at in 0..types.n_items() {
            let target = types.item_attribute_value(at, gio::MENU_ATTRIBUTE_TARGET, None);
            let of = ChartType::from_action(target.unwrap().str().unwrap()).unwrap();
            let mut chart = Chart::new(ChartKind::Line);
            of.give(&mut chart);
            assert_eq!(ChartType::of(&chart), of);
            assert!(!all.contains(&of), "{of:?}");
            all.push(of);
        }
    }
    assert_eq!(counts, [14, 8, 4]);
    for none in ["donut-3d", "scatter-3d", "pie-interactive", "pivot", ""] {
        assert_eq!(ChartType::from_action(none), None, "{none}");
    }
}

/// C5-chart-panes AC-47: the small picture of the row Chart Type is that of the
/// list, made smaller, and a round chart is not a dot in it. T116, S129, S130.
#[test]
fn t116_s129_s130_the_picture_of_the_row_shows_each_type() {
    crate::with_gtk(|| {
        let look = &desk_model::ChartStyle::library()[0].look;
        let (width, height) = (38, 26);
        for of in [Form::Flat, Form::Deep, Form::Interactive]
            .into_iter()
            .flat_map(ChartType::all)
        {
            let mut painted =
                cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
            let cr = cairo::Context::new(&painted).unwrap();
            of.drawing(look)(&gtk::DrawingArea::new(), &cr, width, height);
            drop(cr);
            let line = painted.stride() as usize;
            let data = painted.data().unwrap();
            let rows = data.chunks(line).filter(|row| row.iter().any(|b| *b > 64));
            let rows = rows.count() as i32;
            assert!(rows * 3 > height, "{of:?}: {rows} of {height}");
        }
    });
}

/// C5-chart-panes AC-47. T116, S129, S130.
#[test]
fn t116_s129_s130_chart_type_changes_a_chart_into_any_other() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let pane = Pane::new(editor, 0, ChartKind::Column, |_| {});
            assert!(!pane.is_interactive());
            let button = control::<gtk::MenuButton>(&pane, "Chart Type");
            let top = button.ancestor(adw::PreferencesGroup::static_type());
            let window = gtk::Window::builder().child(&top.unwrap()).build();
            window.present();
            until(|| button.is_mapped());
            let popover = button.popover().unwrap();
            let open = || {
                button.popup();
                until(|| popover.is_mapped());
                pages(popover.upcast_ref())
            };
            let chosen = |grids: &[gtk::FlowBox]| -> Vec<(usize, i32)> {
                let own = grids.iter().enumerate();
                own.flat_map(|(form, grid)| {
                    let chosen = grid.selected_children().into_iter();
                    chosen.map(move |of| (form, of.index()))
                })
                .collect()
            };
            let grids = open();
            let counts: Vec<usize> = grids.iter().map(|grid| names(grid).len()).collect();
            assert_eq!(counts, [14, 8, 4], "{surface}");
            assert_eq!(names(&grids[0])[11..], ["Mixed", "2-Axis", "Radar"]);
            assert_eq!(chosen(&grids), [(0, 0)], "{surface}");
            assert_eq!(button.label().unwrap(), "Column");
            popover.popdown();
            until(|| !popover.is_mapped());

            for (form, at, name, kind) in [
                (1, 1, "3D Stacked Column", ChartKind::StackedColumn),
                (2, 1, "Interactive Bar", ChartKind::Bar),
                (0, 11, "Mixed", ChartKind::Mixed),
                (0, 12, "2-Axis", ChartKind::TwoAxis),
                (1, 7, "3D Pie", ChartKind::Pie),
            ] {
                let picked = open()[form].child_at_index(at).unwrap();
                changes(editor, &format!("{name} on a {surface}"), || {
                    picked.activate();
                });
                until(|| !popover.is_mapped());
                let own = chart(editor);
                assert_eq!(own.kind, kind, "{surface}");
                assert_eq!(
                    (own.three_d, own.interactive.is_some()),
                    (form == 1, form == 2)
                );
                pane.show(editor);
                assert_eq!(button.label().unwrap(), name, "{surface}");
                assert_eq!(chosen(&open()), [(form, at)], "{surface}");
                popover.popdown();
                until(|| !popover.is_mapped());
                // The rows of an interactive chart come with it.
                assert_eq!(pane.is_interactive(), form == 2, "{name} on a {surface}");
            }
            window.destroy();

            // What an interactive chart has of its own.
            let picked = ChartType::from_action("scatter-interactive").unwrap();
            let pane = Pane::new(editor, 0, ChartKind::Scatter, move |chart| {
                picked.give(chart)
            });
            for row in ["Controls", "Data Set Name", "Data Set"] {
                changes(editor, &format!("{row} on a {surface}"), || {
                    choose(&pane, row, 1);
                });
            }
            let own = chart(editor).interactive.unwrap();
            assert_eq!((own.buttons_only, own.shown), (true, 1), "{surface}");
            assert_eq!(own.name, DataSetName::Above, "{surface}");
        });
    });
}

/// C5-chart-panes AC-46. T116, S129, S130, S133: the Chart button has the types
/// of a form in six color schemes.
#[test]
fn t116_s129_s133_the_chart_button_has_the_types_in_six_color_schemes() {
    crate::with_gtk(|| {
        let styles = desk_model::Document::new_word_processing()
            .chart_styles()
            .to_vec();
        let picked = Rc::new(Cell::new(None));
        let own = picked.clone();
        let content = new_charts(&styles, move |style, of| own.set(Some((style, of))));
        let forms = descendants(content.upcast_ref()).into_iter();
        let mut forms = forms.filter_map(|widget| widget.downcast::<adw::ToggleGroup>().ok());
        let forms = forms.next().unwrap();
        for (at, form, count, last) in [
            (0, Form::Flat, 14, ChartKind::Radar),
            (1, Form::Deep, 8, ChartKind::Pie),
            (2, Form::Interactive, 4, ChartKind::Bubble),
        ] {
            forms.set_active(at);
            let pages = pages(content.upcast_ref());
            assert_eq!(pages.len(), 6);
            assert!(pages.iter().all(|page| names(page).len() == count));
            let own = pages[3].child_at_index(count as i32 - 1).unwrap();
            own.activate();
            let of = ChartType { kind: last, form };
            assert_eq!(picked.take(), Some((3, of)));
        }
        // The next form opens on the same page of colors.
        let window = gtk::Window::builder().child(&content).build();
        window.present();
        let shown = || -> adw::Carousel {
            let all = descendants(content.upcast_ref()).into_iter();
            all.filter_map(|of| of.downcast().ok()).next().unwrap()
        };
        let carousel = shown();
        until(|| carousel.is_mapped() && carousel.nth_page(2).width() > 0);
        carousel.scroll_to(&carousel.nth_page(2), false);
        until(|| carousel.position() == 2.0);
        forms.set_active(0);
        let next = shown();
        assert_ne!(next, carousel);
        until(|| next.position() == 2.0);
        window.destroy();
    });
}

/// C5-chart-panes AC-46: the picture of each type is one of its own.
#[test]
fn t116_each_type_has_a_picture_of_its_own() {
    crate::with_gtk(|| {
        let area = gtk::DrawingArea::new();
        let look = desk_model::Document::new_word_processing().chart_styles()[0]
            .look
            .clone();
        let mut drawn = Vec::new();
        let menu = menu();
        // The interactive ones look as those in 2D.
        for at in 0..2 {
            let types = menu.item_link(at, gio::MENU_LINK_SECTION).unwrap();
            for at in 0..types.n_items() {
                let target = types.item_attribute_value(at, gio::MENU_ATTRIBUTE_TARGET, None);
                let of = ChartType::from_action(target.unwrap().str().unwrap()).unwrap();
                let format = gtk::cairo::Format::ARgb32;
                let mut surface = gtk::cairo::ImageSurface::create(format, 72, 46).unwrap();
                let cr = gtk::cairo::Context::new(&surface).unwrap();
                of.drawing(&look)(&area, &cr, 72, 46);
                drop(cr);
                let bytes = surface.data().unwrap().to_vec();
                assert!(bytes.iter().any(|byte| *byte != 0), "{of:?}");
                assert!(!drawn.contains(&bytes), "{of:?}");
                drawn.push(bytes);
            }
        }
        assert_eq!(drawn.len(), 22);
    });
}

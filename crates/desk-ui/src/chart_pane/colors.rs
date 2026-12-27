// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chart Colors of the Chart tab: the fills that all the series take at once.
//! The sets are of Desk, made of its palette and its textures (D-011). The
//! chart shows a set while the pointer is over it. A drag takes one fill of a
//! picture to a series (AC-66).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::chart::{Chart, ChartKind, Collection, SeriesFill, lighter};
use desk_model::{Fill, Frame, GraphicStyle, Shape};

use super::controls::Controls;
use crate::color_popover::shade;
use crate::editing::chart_fills::DraggedFill;
use crate::editing::chart_series::drawn_series;
use crate::i18n::{n_, tr};
use crate::object_styles_pane::{PageToShow, page_dots, show_when_reached};
use crate::ready::{draw, popover_button};
use crate::ready_fills::{small, textures};
use crate::rows;

/// How many fills a picture of a set shows.
const SHOWN: usize = 6;

/// How many sets a page of the popover has.
const PAGE: usize = 6;

/// The fills of a set and its name.
type Set = (Vec<SeriesFill>, String);

/// The row of the colors, with a picture of those that the chart has and the
/// button of the sets. Lines have none, as in iWork (NS-0489).
pub(super) fn group(controls: &Rc<Controls>) -> rows::Group {
    const NAME: &str = n_("Chart Colors");
    let group = controls.group(NAME, |chart| chart.three_d || chart.kind != ChartKind::Line);
    let own: Rc<RefCell<Vec<SeriesFill>>> = Rc::default();
    let picture = picture(&own, 96, 20);
    picture.set_valign(gtk::Align::Center);
    let (button, content) = popover_button(&tr(NAME));
    let row = rows::ActionRow::builder().title(tr("Colors")).build();
    row.add_suffix(&picture);
    row.add_suffix(&button);
    group.add(&row);
    let shown = own.clone();
    controls.on_show(move |chart| {
        let fills = drawn_series(chart).into_iter().map(|s| chart.style(s).fill);
        shown.replace(fills.take(SHOWN).collect());
        picture.queue_draw();
    });

    let all: Rc<RefCell<Vec<Vec<SeriesFill>>>> = Rc::default();
    let sets = all.clone();
    let give = move |chart: &mut Chart, at: usize| {
        if let Some(fills) = sets.borrow().get(at) {
            chart.set_fills(fills);
        }
    };
    let pick = Rc::new(controls.changes(NAME, give.clone()));
    let preview = Rc::new(controls.previews(give));
    let Some(popover) = button.popover() else {
        return group;
    };
    let sets = all.clone();
    let current = controls.asks(move |chart| {
        let sets = sets.borrow();
        sets.iter().position(|fills| chart.has_fills(fills))
    });
    let shown = preview.clone();
    popover.connect_closed(move |_| shown(None));
    // The sets are drawn when they are first asked for.
    popover.connect_show(move |popover| {
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }
        let parts = [
            (n_("Colors"), colors()),
            (n_("Gradients"), gradients()),
            (n_("Textures"), texture_sets()),
        ];
        let fills = parts.iter().flat_map(|(_, sets)| sets);
        all.replace(fills.map(|(fills, _)| fills.clone()).collect());
        let mut chosen = current().flatten();
        let mut first = 0;
        for (title, sets) in parts {
            content.append(&small(&tr(title)));
            // A drag takes a fill out, and does not turn the page.
            let pages = adw::Carousel::builder()
                .spacing(12)
                .allow_mouse_drag(false)
                .build();
            for sets in sets.chunks(PAGE) {
                let page = page(&tr(title), sets, chosen, {
                    let (pick, popover) = (pick.clone(), popover.downgrade());
                    move |at| {
                        if let Some(popover) = popover.upgrade() {
                            popover.popdown();
                        }
                        pick(first + at);
                    }
                });
                for at in 0..sets.len() {
                    let Some(child) = page.child_at_index(at as i32) else {
                        continue;
                    };
                    let motion = gtk::EventControllerMotion::new();
                    let shown = preview.clone();
                    motion.connect_enter(move |_, _, _| shown(Some(first + at)));
                    let shown = preview.clone();
                    motion.connect_leave(move |_| shown(None));
                    child.add_controller(motion);
                }
                show_when_reached(&pages, &page);
                pages.append(&page);
                if page.selected_children().len() == 1 {
                    PageToShow::new(&pages).show(page.upcast(), || {});
                }
                first += sets.len();
                chosen = chosen.and_then(|at| at.checked_sub(sets.len()));
            }
            content.append(&pages);
            if pages.n_pages() > 1 {
                content.append(&page_dots(&pages));
            }
        }
    });
    group
}

/// A page of sets, where `pick` runs with the place of the one chosen.
fn page(
    title: &str,
    sets: &[Set],
    current: Option<usize>,
    pick: impl Fn(usize) + 'static,
) -> gtk::FlowBox {
    let picture = |(fills, name): &Set| {
        let picture = picture(&Rc::new(RefCell::new(fills.clone())), 104, 24);
        (picture.upcast(), name.clone())
    };
    let pictures = sets.iter().map(picture).collect();
    crate::table_styles::pictures(title, pictures, 2, current, pick)
}

/// The fills side by side, as the bars of a chart have them.
fn picture(fills: &Rc<RefCell<Vec<SeriesFill>>>, width: i32, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(width)
        .content_height(height)
        .build();
    let (fills, shown) = (fills.clone(), fills.clone());
    area.set_draw_func(move |_, cr, width, height| {
        let fills = fills.borrow();
        let count = fills.len().clamp(1, SHOWN);
        let wide = f64::from(width) / count as f64;
        for (at, fill) in fills.iter().take(count).enumerate() {
            let frame = Frame::from_pt(at as f64 * wide, 0.0, wide, f64::from(height));
            let look = GraphicStyle {
                fill: fill.as_fill(),
                ..GraphicStyle::default()
            };
            cr.save().ok();
            draw(cr, Shape::Rectangle, frame, look);
            cr.restore().ok();
        }
    });
    let drag = gtk::DragSource::builder()
        .actions(gtk::gdk::DragAction::COPY)
        .build();
    drag.connect_prepare(move |drag, x, _| {
        let fill = fill_at(&shown.borrow(), x / f64::from(drag.widget()?.width()))?;
        let value = DraggedFill(fill).to_value();
        Some(gtk::gdk::ContentProvider::for_value(&value))
    });
    drag.connect_drag_begin(|source, drag| {
        // An open popover keeps the pointer from the chart.
        let own = source.widget();
        let popover = own.and_then(|own| own.ancestor(gtk::Popover::static_type()));
        if let Some(popover) = popover.and_downcast::<gtk::Popover>() {
            popover.popdown();
        }
        let value = drag.content().value(DraggedFill::static_type());
        let fill = value.ok().and_then(|value| value.get().ok());
        let icon = gtk::DragIcon::for_drag(drag).downcast::<gtk::DragIcon>();
        if let (Some(DraggedFill(fill)), Ok(icon)) = (fill, icon) {
            let fills = Rc::new(RefCell::new(vec![fill]));
            icon.set_child(Some(&picture(&fills, 32, 24)));
        }
    });
    area.add_controller(drag);
    area
}

/// The fill at a share of the width of a picture of some.
pub(super) fn fill_at(fills: &[SeriesFill], across: f64) -> Option<SeriesFill> {
    let count = fills.len().min(SHOWN);
    let at = (across.clamp(0.0, 1.0) * count as f64) as usize;
    fills.get(at.min(count.checked_sub(1)?)).cloned()
}

/// The colors of six sets, whose gradients are sets too.
fn mixed() -> [(Vec<desk_model::Rgba>, String); 6] {
    let of = |collection: Collection, count| {
        let fills = (0..count).map(|n| collection.fill(n));
        fills
            .filter_map(|fill| match fill {
                SeriesFill::Color(color) => Some(color),
                _ => None,
            })
            .collect()
    };
    let shades = |all: &[(usize, usize)]| {
        let color = |(hue, at): &(usize, usize)| Some(shade(*hue, *at)?.0);
        all.iter().filter_map(color).collect()
    };
    [
        (of(Collection::Default, 8), tr("Default")),
        (of(Collection::Pastel, 6), tr("Pastel")),
        (
            shades(&[(0, 4), (1, 4), (2, 4), (3, 4), (4, 4), (5, 4), (6, 4)]),
            tr("Deep"),
        ),
        (
            shades(&[(3, 2), (2, 2), (4, 2), (6, 2), (3, 0), (4, 4)]),
            tr("Warm"),
        ),
        (
            shades(&[(0, 2), (1, 2), (5, 2), (0, 0), (1, 4), (5, 0)]),
            tr("Cool"),
        ),
        (of(Collection::Gray, 5), tr("Gray")),
    ]
}

/// The sets of plain colors: those above, and the shades of one hue.
fn colors() -> Vec<Set> {
    const HUES: [(usize, &str); 6] = [
        (0, n_("Blue")),
        (1, n_("Green")),
        (3, n_("Orange")),
        (4, n_("Red")),
        (5, n_("Purple")),
        (6, n_("Brown")),
    ];
    let hues = HUES.map(|(hue, name)| {
        let dark_first = (0..5).rev();
        let shades = dark_first.filter_map(|at| Some(shade(hue, at)?.0));
        (shades.collect(), tr(name))
    });
    let all = mixed().into_iter().chain(hues);
    all.map(|(colors, name)| (colors.into_iter().map(SeriesFill::Color).collect(), name))
        .collect()
}

fn gradients() -> Vec<Set> {
    let kind = tr("Gradients");
    let gradient = |color| SeriesFill::Gradient(lighter(color), color);
    mixed()
        .into_iter()
        .map(|(colors, name)| {
            let fills = colors.into_iter().map(gradient).collect();
            (fills, format!("{kind}, {name}"))
        })
        .collect()
}

/// The textures of Desk, each set from another one on.
fn texture_sets() -> Vec<Set> {
    let all: Vec<(Fill, String)> = textures();
    let set = |first: usize| {
        let mut own = all.clone();
        own.rotate_left(first);
        let name = own.iter().take(2).map(|(_, name)| name.as_str());
        let name = name.collect::<Vec<_>>().join(", ");
        let fills = own
            .into_iter()
            .map(|(fill, _)| SeriesFill::from(Some(fill)));
        (fills.collect(), name)
    };
    (0..all.len()).map(set).collect()
}

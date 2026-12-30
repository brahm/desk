// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Fill, in the Cell tab of the Inspector: the fill of the selected cells, by
//! the same rows as that of an object (TAB-22, B-122-look-of-tables).

use std::rc::Rc;

use desk_model::Fill;

use crate::editing::TextEditor;
use crate::fill_rows::{FillRows, Kind};
use crate::formatting::EditorOf;
use crate::graphic_pane::BLUE;
use crate::i18n::tr;
use crate::rows;

/// The rows of the fill of the cells.
pub struct CellFillRows {
    group: rows::Group,
    fill: Rc<FillRows>,
}

impl CellFillRows {
    pub fn new(editor: EditorOf) -> Self {
        // In the order of Numbers 16.0 (NS-0393).
        let kinds = [
            Kind::Plain,
            Kind::Color,
            Kind::Gradient,
            Kind::Advanced,
            Kind::Image,
            Kind::TintedImage,
        ];
        let fill = FillRows::new(&kinds, &tr("No Fill"));
        let group = rows::Group::builder().title(tr("Fill")).build();
        for row in fill.rows() {
            group.add(row);
        }
        let rows = Rc::downgrade(&fill);
        fill.connect_changed(move || {
            if let (Some(rows), Some(editor)) = (rows.upgrade(), editor()) {
                editor.set_cell_fill(rows.value());
            }
        });
        Self { group, fill }
    }

    /// The group, to add to the Inspector.
    pub fn group(&self) -> &rows::Group {
        &self.group
    }

    /// Shows the fill of the selected cells, or of all those of the selected
    /// table.
    pub fn show(&self, editor: &TextEditor) {
        let Some((table, areas)) = editor.table_areas(true) else {
            return;
        };
        let cells = areas.iter().flat_map(desk_model::table::Area::cells);
        let mut fills = cells
            .filter(|&(row, col)| !table.is_covered(row, col))
            .map(|(row, col)| table.cell_fill(row, col));
        let first = fills.next().flatten();
        let is_color = |fill: &Option<Fill>| matches!(fill, Some(Fill::Color(_)));
        let (mut differ, mut colors) = (false, is_color(&first));
        for fill in fills {
            differ |= fill != first;
            colors &= is_color(&fill);
            if differ && !colors {
                break;
            }
        }
        self.fill.show(first.as_ref(), BLUE);
        self.fill.set_different(differ && !colors, differ && colors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::surfaces_test::{changes, last, on_every_surface, select_cells};
    use desk_model::{Gradient, ImageFill, Picture, Rgba};

    const RED: Rgba = Rgba::rgb(255, 0, 0);

    /// TAB-22 (B-122-look-of-tables AC-21, AC-22, NS-0393, PS-0531, KTAB-06):
    /// the cells of a table take each kind of fill.
    #[test]
    fn b122_ac21_the_cell_tab_fills_the_cells() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let of = editor.clone();
                let pane = CellFillRows::new(Rc::new(move || Some(of.clone())));
                let fill = |row, col| editor.table_selection().unwrap().0.cell_fill(row, col);
                let square = "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'/>";
                let picture = Picture::from_svg(square.as_bytes(), 4.0, 4.0).unwrap();
                let image = |tint| Fill::Image {
                    picture: picture.clone(),
                    mode: ImageFill::Stretch,
                    tint,
                };
                for wanted in [
                    Fill::Color(RED),
                    Fill::Gradient {
                        from: RED,
                        to: Rgba::WHITE,
                        angle: 9000,
                    },
                    Fill::Advanced(Gradient {
                        center: Some((500, 500)),
                        ..Gradient::linear(RED, Rgba::BLACK, 0)
                    }),
                    image(None),
                    image(Some(Rgba { a: 100, ..RED })),
                ] {
                    changes(editor, &format!("{wanted:?} on a {surface}"), || {
                        select_cells(editor, id, (1, 1), (2, 1));
                        pane.show(editor);
                        pane.fill.show(Some(&wanted), BLUE);
                        pane.fill.changed();
                        assert_eq!(fill(1, 1).as_ref(), Some(&wanted), "{surface}");
                        assert_eq!(fill(2, 1).as_ref(), Some(&wanted), "{surface}");
                        assert_ne!(fill(1, 2).as_ref(), Some(&wanted), "{surface}");
                        pane.show(editor);
                        assert_eq!(pane.fill.value().as_ref(), Some(&wanted), "{surface}");
                    });
                }
            });
        });
    }

    /// TAB-22 (B-122-look-of-tables AC-21): No Fill leaves nothing in a cell
    /// whose table fills it, and cells that differ say it.
    #[test]
    fn b122_ac21_no_fill_takes_the_fill_of_the_table_away() {
        crate::with_gtk(|| {
            on_every_surface(|editor, surface| {
                editor.insert_table();
                let id = last(editor);
                let of = editor.clone();
                let pane = CellFillRows::new(Rc::new(move || Some(of.clone())));
                editor.change_table("Test", |table, _| {
                    table.style.header_row_fill = Some(RED);
                });
                let table = || editor.table_selection().unwrap().0;
                let shows_color = |pane: &CellFillRows| {
                    let lines = pane.fill.rows()[1].lines();
                    lines.iter().all(gtk::prelude::WidgetExt::is_visible)
                };
                changes(editor, &format!("no fill on a {surface}"), || {
                    select_cells(editor, id, (0, 1), (0, 1));
                    pane.show(editor);
                    assert!(shows_color(&pane), "{surface}");
                    assert_eq!(pane.fill.value(), Some(Fill::Color(RED)), "{surface}");
                    pane.fill.select(Kind::Plain);
                    assert_eq!(table().cell_fill(0, 1), None, "{surface}");
                });
                select_cells(editor, id, (0, 1), (0, 1));
                assert_eq!(table().cell_fill(0, 2), Some(Fill::Color(RED)), "{surface}");
                // The fill of the table again is no fill of the cell's own.
                editor.set_cell_fill(Some(Fill::Color(RED)));
                assert_eq!(table().cell(0, 1).style.fill, None, "{surface}");
                // A color and none differ in their kind.
                editor.set_cell_fill(None);
                select_cells(editor, id, (0, 1), (0, 2));
                pane.show(editor);
                assert!(!shows_color(&pane), "{surface}");
            });
        });
    }
}

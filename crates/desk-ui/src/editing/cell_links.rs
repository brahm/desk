// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Links in the cells of a table (T093, B-169 AC-15 to AC-18): a cell links
//! all of its text to one place. The commands and the popover of a link are
//! those of the text, in `links.rs`, which hand over to these with cells
//! selected.

use std::sync::Arc;

use desk_layout::PlacedObject;
use desk_model::table::{Area, Cell, Content};
use desk_model::{Edit, ModelError, NodeId, ObjectKind, Table};

use super::objects::{find, hit};
use super::{TextEditor, tables};
use crate::text_nav::SpanRect;

/// The link of the text at a point of the frame of a table.
pub(super) fn link_at(placed: &PlacedObject, x: f32, y: f32) -> Option<Arc<str>> {
    let ObjectKind::Table(table) = &placed.object.kind else {
        return None;
    };
    let layout = placed.table.as_ref()?;
    let at = layout.cell_at(x, y)?;
    let link = table.get(at.0, at.1)?.linked()?;
    let cell = layout.cells.iter().find(|c| (c.row, c.col) == at)?;
    let over = cell.lines.iter().any(|line| {
        let left = line.origin.0 + line.line.x;
        (left..left + line.line.width).contains(&x) && (line.top()..line.bottom()).contains(&y)
    });
    over.then(|| link.clone())
}

/// Links the cells of an area that hold text to a place, or takes their
/// links away.
fn link_area(table: &mut Table, area: Area, link: Option<&Arc<str>>) {
    for (row, col) in area.cells() {
        let cell = table.cell_mut(row, col);
        if matches!(cell.content, Content::Text(_)) {
            cell.link = link.cloned();
        }
    }
}

/// Links the cells of an area of a table, as part of a larger change.
pub(super) fn link_cells(
    edit: &mut Edit,
    (id, area): (NodeId, Area),
    link: &Arc<str>,
) -> Result<(), ModelError> {
    let Some(mut object) = edit.document().objects().get(id).cloned() else {
        return Ok(());
    };
    if let ObjectKind::Table(table) = &mut object.kind {
        link_area(Arc::make_mut(table), area, Some(link));
        edit.untracked(|edit| edit.replace_object(object))?;
    }
    Ok(())
}

impl TextEditor {
    /// The first link of the selected cells.
    pub(super) fn cells_link(&self) -> Option<Arc<str>> {
        let (table, area) = self.table_selection()?;
        let mut cells = area.cells();
        cells.find_map(|(row, col)| table.cell(row, col).linked().cloned())
    }

    /// The text of the selected cell, when it is one and links.
    pub(super) fn linked_cell_text(&self) -> Option<String> {
        let (table, area) = self.table_selection()?;
        let cell = table.cell(area.row, area.col);
        let one = table.span(area.row, area.col) == area;
        match &cell.content {
            Content::Text(text) if one && cell.link.is_some() => Some(text.clone()),
            _ => None,
        }
    }

    /// Changes the text of the selected cell, and keeps its link.
    pub(super) fn set_linked_cell_text(&self, text: &str) {
        self.change_table("Link", |table, cells| {
            let area = cells.area(table);
            table.cell_mut(area.row, area.col).content = Content::Text(text.to_owned());
        });
    }

    /// Links each selected cell with text and no link to the place that its
    /// text names, or to the one of a new link.
    pub(super) fn insert_cell_links(&self) {
        self.rearrange_table("Insert Link", |table, cells| {
            for (row, col) in cells.area(table).cells() {
                let cell: &mut Cell<String> = table.cell_mut(row, col);
                if cell.link.is_none()
                    && let Content::Text(text) = &cell.content
                {
                    cell.link = Some(self.link_for(text).into());
                }
            }
        });
    }

    /// Links the selected cells to a place, or takes their links away.
    pub(super) fn set_cell_links(&self, name: &str, link: Option<&Arc<str>>) {
        self.rearrange_table(name, |table, cells| {
            link_area(table, cells.area(table), link);
        });
    }

    /// Where the first of the selected cells is on its page.
    pub(super) fn first_cell_rect(&self) -> Option<SpanRect> {
        let cells = self.selected_cells()?;
        let (_, area) = self.table_selection()?;
        let state = self.state.borrow();
        let (page, placed) = find(&state.layout, cells.id)?;
        let (x, y, w, h) = placed.table.as_ref()?.cell_rect(area.row, area.col)?;
        let (x, y) = (f64::from(placed.x + x), f64::from(placed.y + y));
        Some(SpanRect {
            page,
            x0: x,
            y0: y,
            x1: x + f64::from(w),
            y1: y + f64::from(h),
            turned: false,
        })
    }

    /// The link of the text of a cell at a point of the area, in a table
    /// whose cells a press there selects.
    pub(super) fn cell_link_under(&self, x: f64, y: f64) -> Option<Arc<str>> {
        let (page, x, y) = self.view.page_at(x, y)?;
        let (x, y) = (x as f32, y as f32);
        let state = self.state.borrow();
        let id = hit(&state.layout, page, x, y, 0.0, state.selectable)?;
        let (_, placed) = find(&state.layout, id)?;
        let pressed = state.objects == [id] || Self::main_document(&state).sheets().is_some();
        if !pressed || placed.object.locked || !tables::shows_cells(&placed) {
            return None;
        }
        let (x, y) = placed.to_frame(x, y);
        link_at(&placed, x, y)
    }

    /// The one that a click there follows: none while the links of the
    /// document are inactive.
    pub(super) fn active_cell_link(&self, x: f64, y: f64) -> Option<Arc<str>> {
        let active = !self.document().text_settings().links_inactive;
        self.cell_link_under(x, y).filter(|_| active)
    }
}

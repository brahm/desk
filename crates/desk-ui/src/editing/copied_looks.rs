// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copy Style and Paste Style (STY-08, B-126): one pair of commands takes
//! the look of the text, of an object, of cells, of a table or of a chart,
//! and gives it to others of this document or of another one, as in iWork
//! 16.0. The buttons of the Table and Chart tabs share what was copied.

use std::cell::RefCell;
use std::sync::Arc;

use desk_model::chart::ChartLook;
use desk_model::table::{Area, Border, BorderSet, TableStyle};
use desk_model::{
    CellStyle, CopiedStyle, GraphicStyle, Length, Object, ObjectKind, ObjectStyleKind, Position,
    Story, StyleId, Table, VerticalAlignment,
};

use super::TextEditor;

/// What Copy Style took.
#[derive(Clone)]
enum Copied {
    Text(Box<CopiedStyle>),
    Object(Box<ObjectLook>),
    Cell(Box<CellLook>),
    /// With the name of the style that the table follows.
    Table(Box<TableStyle>, Option<Arc<str>>),
    /// With the name of the style that the chart was given.
    Chart(ChartLook, Option<String>),
}

thread_local! {
    /// What was copied, for Paste Style in any window.
    static COPIED: RefCell<Option<Copied>> = const { RefCell::new(None) };
}

/// The look of an object: its fill, line, shadow and the rest, the style it
/// took, and how its text is set.
#[derive(Clone)]
struct ObjectLook {
    kind: Option<ObjectStyleKind>,
    graphic: GraphicStyle,
    style: Option<StyleId>,
    text: Option<(CopiedStyle, Length, VerticalAlignment)>,
}

impl ObjectLook {
    /// What an object that takes the look has: a line takes no fill and
    /// keeps its ends, and a picture and a movie take no fill either.
    fn worn_by(&self, object: &Object) -> GraphicStyle {
        let filled = |kind| {
            matches!(
                kind,
                Some(ObjectStyleKind::Shape | ObjectStyleKind::TextBox)
            )
        };
        let kind = ObjectStyleKind::of(&object.kind);
        let mut graphic = self.graphic.clone();
        if !(filled(self.kind) && filled(kind)) {
            graphic.fill = object.style.fill.clone();
        }
        if let Some(stroke) = &mut graphic.stroke {
            let own = object
                .style
                .stroke
                .filter(|_| kind == Some(ObjectStyleKind::Line));
            (stroke.start, stroke.end) = own.map_or_else(Default::default, |s| (s.start, s.end));
        }
        graphic
    }
}

/// The look of a cell, with the lines above, below, before and after it.
#[derive(Clone)]
struct CellLook {
    style: CellStyle,
    borders: [Option<Border>; 4],
}

impl CellLook {
    fn of(table: &Table, (row, col): (u32, u32)) -> Self {
        let cell = table.span(row, col);
        let (row, col) = (cell.row, cell.col);
        Self {
            style: table.cell(row, col).style.clone(),
            borders: [
                table.h_border(row, col),
                table.h_border(cell.row_end(), col),
                table.v_border(row, col),
                table.v_border(row, cell.col_end()),
            ],
        }
    }

    fn give(&self, table: &mut Table, (row, col): (u32, u32)) {
        table.cell_mut(row, col).style = self.style.clone();
        let cell = table.span(row, col);
        let sides = [
            BorderSet::Top,
            BorderSet::Bottom,
            BorderSet::Left,
            BorderSet::Right,
        ];
        for (side, line) in sides.into_iter().zip(self.borders) {
            table.set_borders(cell, side, line);
        }
    }
}

impl TextEditor {
    /// Whether cells are selected.
    pub(super) fn in_cells(&self) -> bool {
        self.state.borrow().cells.is_some()
    }

    /// Keeps a look for Paste Style, which may now run.
    fn keep_look(&self, copied: Copied) {
        COPIED.with(|c| *c.borrow_mut() = Some(copied));
        self.selection_changed();
    }

    /// Takes the look of what is selected, for Paste Style: of the text at
    /// the cursor, of the first cell, or of the one object selected.
    pub fn copy_style(&self) {
        let copied = if self.story().is_some() || !self.has_selected_objects() {
            let start = self.selected_positions().map(|(start, _)| start);
            let state = self.state.borrow();
            start
                .and_then(|start| state.editor.document().copy_style(start).ok())
                .map(|style| Copied::Text(Box::new(style)))
        } else if let Some(chart) = self.selected_chart() {
            let look = ChartLook::of(&chart);
            Some(Copied::Chart(look, chart.follows.clone()))
        } else if self.in_cells() {
            self.table_selection().map(|(table, area)| {
                Copied::Cell(Box::new(CellLook::of(&table, (area.row, area.col))))
            })
        } else {
            self.look_of_object()
                .map(|look| Copied::Object(Box::new(look)))
        };
        if let Some(copied) = copied {
            self.keep_look(copied);
        }
    }

    /// The look of the one object selected.
    fn look_of_object(&self) -> Option<ObjectLook> {
        let state = self.state.borrow();
        let document = state.editor.document();
        let [id] = state.objects[..] else { return None };
        let object = document.objects().get(id).filter(|o| has_look(&o.kind))?;
        let head = document.text_box_heads().get(&id).copied().unwrap_or(id);
        let text = object.text_box().and_then(|text| {
            let paragraphs = document.story_paragraphs(Story::TextBox(head));
            let first = Position::new(paragraphs.first()?.id(), 0);
            let style = document.with_body(paragraphs).copy_style(first).ok()?;
            Some((style, text.inset, text.vertical))
        });
        Some(ObjectLook {
            kind: ObjectStyleKind::of(&object.kind),
            graphic: object.style.clone(),
            style: object.object_style,
            text,
        })
    }

    /// Whether what Copy Style took fits what is selected.
    pub fn can_paste_style(&self) -> bool {
        let text = self.story().is_some() || !self.has_selected_objects();
        COPIED.with(|c| match &*c.borrow() {
            None => false,
            Some(Copied::Text(_)) if text => self.takes_styles(),
            Some(Copied::Object(look)) if text => look.text.is_some() && self.takes_styles(),
            Some(_) if text => false,
            Some(Copied::Text(_)) => {
                self.any_selected(|o| o.holds_text() || matches!(o.kind, ObjectKind::Table(_)))
            }
            Some(Copied::Cell(_)) => self.in_cells(),
            Some(Copied::Table(..)) => self.table_selection().is_some() && !self.in_cells(),
            Some(Copied::Chart(..)) => self.selected_chart().is_some(),
            Some(Copied::Object(_)) => self.any_selected(takes_object_look),
        })
    }

    /// Whether one of the objects selected is not locked and is as `is`
    /// says.
    fn any_selected(&self, is: fn(&Object) -> bool) -> bool {
        let state = self.state.borrow();
        let objects = state.editor.document().objects();
        let mut selected = state.objects.iter().filter_map(|id| objects.get(*id));
        selected.any(|object| !object.locked && is(object))
    }

    /// Gives what is selected the look that Copy Style took, in one step.
    pub fn paste_style(&self) {
        if !self.can_paste_style() {
            return;
        }
        let give = |style: &_| {
            let give = |edit: &mut desk_model::Edit, from, to| edit.paste_style(from, to, style);
            if !self.format_object_texts("Paste Style", give) {
                self.format_ranges("Paste Style", give);
            }
        };
        let text = self.story().is_some() || !self.has_selected_objects();
        match COPIED.with(|c| c.borrow().clone()) {
            None => {}
            Some(Copied::Text(style)) => give(&style),
            // Text takes that of the text of the object, as in Pages 16.0.
            Some(Copied::Object(look)) if text => {
                if let Some((style, ..)) = &look.text {
                    give(style);
                }
            }
            Some(Copied::Object(look)) => self.paste_object_look(&look),
            Some(Copied::Cell(look)) => {
                let areas = self.areas_to_change();
                self.rearrange_table("Paste Style", |table, _| {
                    for place in areas.iter().flat_map(Area::cells) {
                        look.give(table, place);
                    }
                });
            }
            Some(Copied::Table(..)) => self.paste_table_style(),
            Some(Copied::Chart(..)) => self.paste_chart_style(),
        }
    }

    /// Gives the look of an object to the objects selected that take one.
    fn paste_object_look(&self, look: &ObjectLook) {
        self.arrange_objects("Paste Style", |edit, ids| {
            let heads = edit.document().text_box_heads();
            for &id in ids {
                let Some(before) = edit.document().objects().get(id).cloned() else {
                    continue;
                };
                if before.locked || !takes_object_look(&before) {
                    continue;
                }
                let mut object = before.clone();
                object.style = look.worn_by(&before);
                object.object_style = look
                    .style
                    .filter(|_| look.kind == ObjectStyleKind::of(&object.kind))
                    .filter(|style| {
                        let styles = edit.document().object_styles();
                        styles.get(*style).is_some_and(|s| s.matches(&object.style))
                    });
                if let (Some((_, inset, vertical)), Some(text)) =
                    (&look.text, object.text_box_mut())
                {
                    (text.inset, text.vertical) = (*inset, *vertical);
                }
                super::objects::refresh_contour(&mut object, &before);
                if object != before {
                    edit.replace_object(object)?;
                }
                if let Some((style, ..)) = &look.text
                    && before.holds_text()
                {
                    edit.format_whole_story(
                        Story::TextBox(heads.get(&id).copied().unwrap_or(id)),
                        |edit, from, to| edit.paste_style(from, to, style),
                    )?;
                }
            }
            Ok(None)
        });
    }

    /// Takes the look of the whole table selected, for Paste Table Style.
    pub fn copy_table_style(&self) {
        if let Some((table, _)) = self.table_selection() {
            let document = self.document();
            let style = document.table_styles().of_table(&table);
            let name = style.map(|style| style.name.clone());
            self.keep_look(Copied::Table(Box::new(table.style.clone()), name));
        }
    }

    /// Whether the look of a table was copied.
    pub fn can_paste_table_style(&self) -> bool {
        COPIED.with(|c| matches!(&*c.borrow(), Some(Copied::Table(..))))
    }

    /// Gives the selected tables the look copied from another.
    pub fn paste_table_style(&self) {
        if let Some(Copied::Table(look, name)) = COPIED.with(|c| c.borrow().clone()) {
            self.leave_cell_for_change();
            self.arrange_objects("Paste Table Style", |edit, ids| {
                let styles = edit.document().table_styles();
                let style = name.and_then(|name| styles.by_name(&name)).map(|s| s.id);
                edit.apply_table_look(ids, &look, style)?;
                Ok(None)
            });
        }
    }

    /// Whether the look of a chart was copied.
    pub fn can_paste_chart_style(&self) -> bool {
        COPIED.with(|c| matches!(&*c.borrow(), Some(Copied::Chart(..))))
    }

    /// Gives the selected chart the look copied from another.
    pub fn paste_chart_style(&self) {
        if let Some(Copied::Chart(look, style)) = COPIED.with(|c| c.borrow().clone()) {
            self.change_chart("Paste Chart Style", |chart| {
                look.apply_to(chart);
                chart.follows = style;
            });
        }
    }
}

/// Whether Copy Style takes the look of an object of a kind, as the menus
/// of iWork 16.0 turn it on: not of a group (NS-0316), of a whole table
/// (PS-2225), of an equation (PS-2195) or of an image gallery (PS-1765).
pub(super) fn has_look(kind: &ObjectKind) -> bool {
    !matches!(
        kind,
        ObjectKind::Group(_)
            | ObjectKind::Table(_)
            | ObjectKind::Equation(_)
            | ObjectKind::Gallery(_)
    )
}

/// Whether an object takes the look of another: those that have one, but a
/// chart, which takes that of a chart, and a sound, which shows none.
fn takes_object_look(object: &Object) -> bool {
    let shows = match &object.kind {
        ObjectKind::Chart(_) => false,
        ObjectKind::Media(media) => !media.is_sound(),
        _ => true,
    };
    shows && has_look(&object.kind)
}

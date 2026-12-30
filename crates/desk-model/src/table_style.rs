// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table styles of a document: named looks of tables, which the Table
//! button shows when inserting a table and the Table tab of the Format
//! pane shows for the selected one (PXV-14, TAB-04).
//!
//! A table style is the fills of the headers, the footers and the body,
//! the color of every other row, the font, the room in the cells and the
//! lines of the cells. Applying it gives the table that look, keeping its
//! cells and their own formatting. A new document has six, which
//! Create Table Style adds to from a table; Copy Table Style and Paste
//! Table Style pass the look of one table to another.

use std::sync::Arc;

use crate::Table;
use crate::cell_text;
use crate::error::ModelError;
use crate::format::CharAttrs;
use crate::id::NodeId;
use crate::object::ObjectKind;
use crate::op::Op;
use crate::style::StyleId;
use crate::transaction::Edit;
use crate::units::Length;
use desk_table::{Border, Line, Lines, Rgba, TableStyle};

/// A table style of the document.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableStyleEntry {
    /// The identifier.
    pub id: StyleId,
    /// The name, which the user may change.
    pub name: Arc<str>,
    /// The look.
    pub look: TableStyle,
}

/// The table styles of a document, in their order on the pages of the
/// Table button and the Table tab.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TableStyles(Vec<TableStyleEntry>);

/// A look of the library: the fills of the header row, the header column
/// and the body, the color of every other row, and the color of the lines.
fn library_look(
    header_row: Option<Rgba>,
    header_column: Option<Rgba>,
    alternating: Option<Rgba>,
    line: Rgba,
) -> TableStyle {
    TableStyle {
        header_row_fill: header_row,
        header_column_fill: header_column,
        footer_fill: header_column,
        alternating,
        lines: Lines::all(Line::new(Border::solid(1_000, line))),
        ..TableStyle::default()
    }
}

/// The six table styles of a new document, by name: the look of new
/// tables first, then plain, blue, green, orange and striped.
pub fn library() -> [(&'static str, TableStyle); 6] {
    let rgb = Rgba::rgb;
    [
        ("Basic", TableStyle::default()),
        (
            "Plain",
            library_look(None, None, None, rgb(0xd0, 0xd0, 0xd0)),
        ),
        (
            "Blue",
            library_look(
                Some(rgb(0xc6, 0xdb, 0xf3)),
                Some(rgb(0xdd, 0xe9, 0xf7)),
                None,
                rgb(0x8f, 0xb3, 0xdd),
            ),
        ),
        (
            "Green",
            library_look(
                Some(rgb(0xcf, 0xe8, 0xd2)),
                Some(rgb(0xe3, 0xf2, 0xe4)),
                None,
                rgb(0x8c, 0xc5, 0x96),
            ),
        ),
        (
            "Orange",
            library_look(
                Some(rgb(0xfb, 0xdc, 0xc0)),
                Some(rgb(0xfd, 0xe9, 0xd7)),
                None,
                rgb(0xe8, 0xa7, 0x6d),
            ),
        ),
        (
            "Striped",
            library_look(
                Some(rgb(0xd9, 0xd9, 0xd9)),
                None,
                Some(rgb(0xf2, 0xf2, 0xf2)),
                rgb(0xbf, 0xbf, 0xbf),
            ),
        ),
    ]
}

/// Sets the size of the text of a table, in thousandths of a point. The text
/// that has a size of its own changes by as much, so that it stays as much
/// larger or smaller than the other (NXVI-15).
pub fn set_table_font_size(table: &mut Table, size: u32) {
    let step = i64::from(size) - i64::from(table.style.font_size);
    table.style.font_size = size;
    let stepped = |attrs: &mut CharAttrs| {
        if let Some(own) = attrs.font_size {
            let size = (i64::from(own.millipoints()) + step).clamp(1_000, 1_638_000);
            attrs.font_size = Some(Length::from_millipoints(size as i32));
        }
    };
    let mut shared = Arc::new(table.clone());
    cell_text::map_paragraphs(&mut shared, &|paragraph| {
        cell_text::with_letters(std::slice::from_ref(paragraph), stepped).remove(0)
    });
    *table = Arc::unwrap_or_clone(shared);
}

impl TableStyles {
    /// The six styles of a new document.
    pub fn library(mut new_id: impl FnMut() -> NodeId) -> Self {
        Self(
            library()
                .into_iter()
                .map(|(name, look)| TableStyleEntry {
                    id: new_id(),
                    name: name.into(),
                    look,
                })
                .collect(),
        )
    }

    /// The styles from a list, as a file keeps them.
    pub fn from_entries(entries: Vec<TableStyleEntry>) -> Self {
        Self(entries)
    }

    /// The styles, in order.
    pub fn iter(&self) -> impl Iterator<Item = &TableStyleEntry> {
        self.0.iter()
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A style by its identifier.
    pub fn get(&self, id: StyleId) -> Option<&TableStyleEntry> {
        self.0.iter().find(|s| s.id == id)
    }

    /// The first style with the look of a table, which the Table tab
    /// shows as chosen.
    pub fn matching(&self, look: &TableStyle) -> Option<&TableStyleEntry> {
        self.0.iter().find(|s| s.look.looks_like(look))
    }
}

impl crate::Document {
    /// The table styles.
    pub fn table_styles(&self) -> &TableStyles {
        &self.table_styles
    }
}

impl Edit {
    /// Sets every table style at once.
    pub fn set_table_styles(&mut self, styles: TableStyles) -> Result<(), ModelError> {
        if *self.document().table_styles() == styles {
            return Ok(());
        }
        self.apply(Op::SetTableStyles { styles }).map(drop)
    }

    /// Gives tables a look, keeping their cells. Locked tables and other
    /// objects stay as they are.
    pub fn apply_table_look(
        &mut self,
        ids: &[NodeId],
        look: &TableStyle,
    ) -> Result<(), ModelError> {
        for id in ids {
            let Some(mut object) = self.document().objects().get(*id).cloned() else {
                continue;
            };
            let ObjectKind::Table(table) = &object.kind else {
                continue;
            };
            if object.locked {
                continue;
            }
            let mut table = (**table).clone();
            table.style = look.clone();
            object.kind = ObjectKind::Table(Arc::new(table));
            self.replace_object(object)?;
        }
        Ok(())
    }

    /// Gives tables the look of a table style.
    pub fn apply_table_style(&mut self, ids: &[NodeId], style: StyleId) -> Result<(), ModelError> {
        let look = self
            .document()
            .table_styles()
            .get(style)
            .map(|s| s.look.clone())
            .ok_or(ModelError::UnknownStyle(style))?;
        self.apply_table_look(ids, &look)
    }

    /// Adds a table style with the look of a table, after the others, as
    /// Create Table Style does. Its name is `name` with the first number
    /// for `{number}` that no other style has, as "Table Style 1". The new
    /// style, or none when `id` is no table.
    pub fn create_table_style(
        &mut self,
        id: NodeId,
        name: &str,
    ) -> Result<Option<StyleId>, ModelError> {
        let Some(ObjectKind::Table(table)) =
            self.document().objects().get(id).map(|o| o.kind.clone())
        else {
            return Ok(None);
        };
        let mut styles = self.document().table_styles().clone();
        let taken = |n: &str| styles.iter().any(|s| &*s.name == n);
        let name = (1..)
            .map(|n| name.replace("{number}", &n.to_string()))
            .find(|n| !taken(n))
            .unwrap_or_default();
        let style = self.new_id();
        styles.0.push(TableStyleEntry {
            id: style,
            name: name.into(),
            look: table.style.clone(),
        });
        self.set_table_styles(styles)?;
        Ok(Some(style))
    }

    /// Renames a table style.
    pub fn rename_table_style(&mut self, style: StyleId, name: &str) -> Result<(), ModelError> {
        let mut styles = self.document().table_styles().clone();
        let entry = styles
            .0
            .iter_mut()
            .find(|s| s.id == style)
            .ok_or(ModelError::UnknownStyle(style))?;
        entry.name = name.into();
        self.set_table_styles(styles)
    }

    /// Takes out a table style; the tables keep their look.
    pub fn delete_table_style(&mut self, style: StyleId) -> Result<(), ModelError> {
        let mut styles = self.document().table_styles().clone();
        let before = styles.len();
        styles.0.retain(|s| s.id != style);
        if styles.len() == before {
            return Err(ModelError::UnknownStyle(style));
        }
        self.set_table_styles(styles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{Frame, Object};
    use crate::{Document, Editor};

    #[test]
    fn pxv_14_tab_04_tables_take_table_styles() {
        let mut editor = Editor::new(Document::new_word_processing());
        let styles: Vec<StyleId> = editor
            .document()
            .table_styles()
            .iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(styles.len(), 6);
        let add = |editor: &mut Editor| {
            editor
                .edit("Insert Table", |edit| {
                    let id = edit.new_id();
                    edit.add_object(Object::new(
                        id,
                        ObjectKind::Table(Arc::new(crate::Table::new(3, 3))),
                        Frame::from_pt(0.0, 0.0, 216.0, 60.0),
                    ))?;
                    Ok(id)
                })
                .unwrap()
        };
        let (a, b) = (add(&mut editor), add(&mut editor));
        let look = |editor: &Editor, id| match &editor.document().objects().get(id).unwrap().kind {
            ObjectKind::Table(t) => t.style.clone(),
            _ => unreachable!(),
        };
        // A new table has the look of the first style.
        assert_eq!(
            editor
                .document()
                .table_styles()
                .matching(&look(&editor, a))
                .map(|s| s.id),
            Some(styles[0])
        );
        // Applying the blue style gives its fills and lines to every cell.
        editor
            .edit("Table Style", |e| e.apply_table_style(&[a], styles[2]))
            .unwrap();
        let blue = editor
            .document()
            .table_styles()
            .get(styles[2])
            .unwrap()
            .look
            .clone();
        assert_eq!(look(&editor, a), blue);
        // Copy and Paste Table Style pass the look to another table.
        let copied = look(&editor, a);
        editor
            .edit("Paste Table Style", |e| e.apply_table_look(&[b], &copied))
            .unwrap();
        assert_eq!(look(&editor, b), blue);
        // Create Table Style adds one with the look of a table, named
        // with the first free number.
        let mut striped = look(&editor, b);
        striped.alternating = Some(Rgba::rgb(1, 2, 3));
        editor
            .edit("Look", |e| e.apply_table_look(&[b], &striped))
            .unwrap();
        let made = editor
            .edit("Create Table Style", |e| {
                e.create_table_style(b, "Table Style {number}")
            })
            .unwrap()
            .unwrap();
        let entry = editor.document().table_styles().get(made).unwrap();
        assert_eq!(&*entry.name, "Table Style 1");
        assert_eq!(entry.look, striped);
        editor
            .edit("Rename", |e| e.rename_table_style(made, "Mine"))
            .unwrap();
        editor
            .edit("Delete", |e| e.delete_table_style(made))
            .unwrap();
        assert_eq!(editor.document().table_styles().len(), 6);
        // Undo brings the style back.
        editor.undo().unwrap();
        assert_eq!(editor.document().table_styles().len(), 7);
    }

    /// T067 (B-122-look-of-tables AC-14, NXVI-15): the text with a size of
    /// its own stays as much larger than the other.
    #[test]
    fn b122_t067_the_size_of_a_table_keeps_the_differences() {
        let sized = |size: f64| CharAttrs {
            font_size: Some(Length::from_pt(size)),
            ..CharAttrs::default()
        };
        let mut table = Table::new(3, 2);
        let own = |table: &Table| table.cell(0, 0).style.text.letters().font_size;
        let look = &mut table.cell_mut(0, 0).style.text;
        look.change_letters(|letters| *letters = sized(18.0));
        let runs = ["a", "b"].map(|text| crate::Run::with_attrs(text, None, sized(1.5)));
        let words = crate::Paragraph::from_runs(table_id(), table_id(), Default::default(), runs);
        table.cell_mut(1, 1).content =
            desk_table::Content::Text(crate::RichText::from_paragraphs([words.unwrap()]));
        let size = table.style.font_size;
        set_table_font_size(&mut table, size + 4_000);
        assert_eq!(table.style.font_size, size + 4_000);
        assert_eq!(own(&table), Some(Length::from_pt(22.0)));
        assert_eq!(table.cell(2, 0).style.text.letters().font_size, None);
        let desk_table::Content::Text(text) = &table.cell(1, 1).content else {
            unreachable!()
        };
        let read = |text: &crate::RichText| {
            let paragraphs = text.paragraphs();
            let run = paragraphs[0].runs().next().unwrap();
            run.attrs.font_size.unwrap().to_pt()
        };
        assert_eq!(read(text), 5.5);
        // No text is smaller than a point.
        set_table_font_size(&mut table, 1_000);
        let desk_table::Content::Text(text) = &table.cell(1, 1).content else {
            unreachable!()
        };
        assert_eq!(read(text), 1.0);
    }

    fn table_id() -> NodeId {
        NodeId::from_nonzero(std::num::NonZeroU64::MIN)
    }
}

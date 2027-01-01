// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The table styles of a document: named looks of tables, which the Table
//! button shows when inserting a table and the Table tab of the Format
//! pane shows for the selected one (PXV-14, TAB-04).
//!
//! A table style is the fills of the headers, the footers and the body,
//! the color of every other row, the font, the room in the cells and the
//! lines of the cells. Applying it gives the table that look, keeping its
//! cells and their own formatting, and the table follows the style from then
//! on. A new document has twelve, to which Create Style adds one with the
//! look of a table.

use std::sync::Arc;

use crate::Length;
use crate::Table;
use crate::cell_text::{self, CELL_STYLE};
use crate::error::ModelError;
use crate::format::CharAttrs;
use crate::id::NodeId;
use crate::object::{Object, ObjectKind};
use crate::op::Op;
use crate::style::{StyleId, Styles};
use crate::transaction::Edit;
use desk_table::{Border, Line, Lines, PartText, PartTexts, Region, Rgba, TableStyle, most};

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
pub struct TableStyles {
    styles: Vec<TableStyleEntry>,
    /// The style of new tables, when it is not the first (NEST-05).
    default: Option<StyleId>,
}

/// The look of a table in a color, as the approved mockups have it: the header
/// row in the color with white text, or in a tint of it, and lines and header
/// columns in lighter ones.
pub fn look_of_color(color: Rgba, light: bool) -> TableStyle {
    let tint = |percent: u16| {
        let part = |v: u8| (255 - (255 - u16::from(v)) * percent / 100) as u8;
        Rgba::rgb(part(color.r), part(color.g), part(color.b))
    };
    let text = |color| PartText { color, bold: true };
    TableStyle {
        header_row_fill: Some(if light { tint(18) } else { color }),
        header_column_fill: Some(tint(12)),
        footer_fill: Some(tint(18)),
        texts: PartTexts {
            header_row: text(if light { Rgba::BLACK } else { Rgba::WHITE }),
            header_column: text(Rgba::BLACK),
            footer: text(Rgba::BLACK),
            body: PartText::PLAIN,
        },
        lines: Lines::all(Line::new(Border::solid(1_000, tint(35)))),
        ..TableStyle::default()
    }
}

/// The twelve table styles of a new document, by name, in two pages of six
/// colors: the look of new tables first, and on the second page those of light
/// headers.
pub fn library() -> [(&'static str, TableStyle); 12] {
    const COLORS: [Rgba; 6] = [
        Rgba::rgb(0x3d, 0x53, 0x73),
        Rgba::rgb(0x5e, 0x5c, 0x64),
        Rgba::rgb(0x1c, 0x71, 0xd8),
        Rgba::rgb(0x26, 0xa2, 0x69),
        Rgba::rgb(0xe6, 0x61, 0x00),
        Rgba::rgb(0xc0, 0x1c, 0x28),
    ];
    const NAMES: [&str; 12] = [
        "Basic",
        "Gray",
        "Blue",
        "Green",
        "Orange",
        "Red",
        "Plain",
        "Light Gray",
        "Light Blue",
        "Light Green",
        "Light Orange",
        "Light Red",
    ];
    std::array::from_fn(|i| (NAMES[i], look_of_color(COLORS[i % 6], i >= 6)))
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

/// Gives the look of a table what most of its cells have in each part, their
/// fills, borders and text, which these have as their own no more: all of it
/// looks as before (NEST-03).
fn settle_look(table: &mut Table, styles: &Styles) {
    table.settle_lines();
    table.settle_fills();
    // What a cell shows, of what the look of a table sets for letters. A
    // paragraph style or a character style keeps its own.
    let base = |table: &Table| cell_text::table_look(&table.style, false).1;
    let was = base(table);
    let places: Vec<(u32, u32)> = table.whole().cells().collect();
    let shown: Vec<Option<CharAttrs>> = (places.iter())
        .map(|&(row, col)| {
            let style = &table.cell(row, col).style;
            let look = style.text.paragraph();
            let letter = look.runs().next()?;
            (look.style() == CELL_STYLE && letter.style.is_none()).then(|| {
                let mut letters = was.clone();
                let part = table.region(row, col);
                letters.merge(cell_text::look_in(table, part, style, styles).letters());
                letters
            })
        })
        .collect();
    let seen = || {
        let cells = places.iter().zip(&shown);
        cells.filter_map(|(&(row, col), letters)| {
            let letters = letters.as_ref()?;
            (!table.is_covered(row, col)).then(|| (table.region(row, col), letters))
        })
    };
    let family = most(seen().map(|(_, letters)| letters.font_family.clone())).flatten();
    let size = most(seen().map(|(_, letters)| letters.font_size)).flatten();
    let parts = [
        Region::HeaderRow,
        Region::HeaderColumn,
        Region::Footer,
        Region::Body,
    ];
    let texts = parts.map(|part| {
        let of_part = seen().filter(|(of, _)| *of == part);
        let text = most(of_part.map(|(_, letters)| (letters.color, letters.weight)));
        (part, text)
    });
    let style = &mut table.style;
    if let Some(family) = family {
        style.font = family.to_string();
    }
    if let Some(size) = size {
        style.font_size = size.millipoints().max(0) as u32;
    }
    for (part, text) in texts {
        if let Some((Some(color), Some(weight))) = text {
            let bold = weight.is_bold();
            *style.texts.of_mut(part) = PartText { color, bold };
        }
    }
    let base = base(table);
    for (&(row, col), letters) in places.iter().zip(&shown) {
        let Some(letters) = letters else { continue };
        let part = table.region(row, col);
        let own = cell_text::without_part(&table.style, part, letters, &base);
        if *table.cell(row, col).style.text.letters() != own {
            let look = &mut table.cell_mut(row, col).style.text;
            look.change_letters(|letters| *letters = own);
        }
    }
}

impl TableStyles {
    /// The styles of a new document.
    pub fn library(mut new_id: impl FnMut() -> NodeId) -> Self {
        let entry = |(name, look): (&str, _)| TableStyleEntry {
            id: new_id(),
            name: name.into(),
            look,
        };
        Self {
            styles: library().into_iter().map(entry).collect(),
            default: None,
        }
    }

    /// The styles from a list and the one of new tables, as a file keeps them.
    pub fn from_entries(styles: Vec<TableStyleEntry>, default: Option<StyleId>) -> Self {
        Self { styles, default }
    }

    /// The styles, in order.
    pub fn iter(&self) -> impl Iterator<Item = &TableStyleEntry> {
        self.styles.iter()
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.styles.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }

    /// A style by its identifier.
    pub fn get(&self, id: StyleId) -> Option<&TableStyleEntry> {
        self.styles.iter().find(|s| s.id == id)
    }

    /// The style that was set as that of new tables.
    pub fn default_set(&self) -> Option<StyleId> {
        self.default.filter(|id| self.get(*id).is_some())
    }

    /// The style that new tables take: the first, unless another was set.
    pub fn of_new_tables(&self) -> Option<&TableStyleEntry> {
        let set = self.default_set().and_then(|id| self.get(id));
        set.or_else(|| self.styles.first())
    }

    /// The style of a table: the one it follows, or else the first with its
    /// look.
    pub fn of_table(&self, table: &Table) -> Option<&TableStyleEntry> {
        let followed = table
            .follows
            .and_then(|id| self.get(NodeId::from_nonzero(id)));
        followed.or_else(|| self.styles.iter().find(|s| s.look.looks_like(&table.style)))
    }

    /// Gives a new table the look of a style, or else that of new tables.
    pub fn dress(&self, table: &mut Table, style: Option<StyleId>) {
        let style = style.and_then(|id| self.get(id));
        if let Some(style) = style.or_else(|| self.of_new_tables()) {
            wear(table, style);
        }
    }

    /// A style by its name.
    pub fn by_name(&self, name: &str) -> Option<&TableStyleEntry> {
        self.styles.iter().find(|s| &*s.name == name)
    }
}

/// `name` with the first number for `{number}` that makes a name that is not
/// `taken`. A name without `{number}` gets the number at its end when it is
/// taken.
pub(crate) fn unused_name(name: &str, taken: impl Fn(&str) -> bool) -> Arc<str> {
    let marked = name.contains("{number}");
    if !marked && !taken(name) {
        return name.into();
    }
    let numbered = |n: u32| match marked {
        true => name.replace("{number}", &n.to_string()),
        false => format!("{name} {n}"),
    };
    let free = (1..).map(numbered).find(|name| !taken(name));
    free.unwrap_or_default().into()
}

impl crate::Document {
    /// The table styles.
    pub fn table_styles(&self) -> &TableStyles {
        &self.table_styles
    }
}

/// Gives a table the look of a style, which it follows from then on.
fn wear(table: &mut Table, style: &TableStyleEntry) {
    table.style = style.look.clone();
    table.follows = Some(style.id.nonzero());
}

impl Edit {
    /// Sets every table style at once.
    pub fn set_table_styles(&mut self, styles: TableStyles) -> Result<(), ModelError> {
        if *self.document().table_styles() == styles {
            return Ok(());
        }
        self.apply(Op::SetTableStyles { styles }).map(drop)
    }

    fn change_table_styles<T>(
        &mut self,
        change: impl FnOnce(&mut TableStyles) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        let mut styles = self.document().table_styles().clone();
        let value = change(&mut styles)?;
        self.set_table_styles(styles)?;
        Ok(value)
    }

    fn table_style(&self, id: StyleId) -> Result<TableStyleEntry, ModelError> {
        let style = self.document().table_styles().get(id).cloned();
        style.ok_or(ModelError::UnknownStyle(id))
    }

    /// Changes those of some objects that are tables and are not locked.
    fn change_tables(
        &mut self,
        ids: &[NodeId],
        change: impl Fn(&mut Table),
    ) -> Result<(), ModelError> {
        for id in ids {
            let Some(mut object) = self.document().objects().get(*id).cloned() else {
                continue;
            };
            let ObjectKind::Table(table) = &mut object.kind else {
                continue;
            };
            if object.locked {
                continue;
            }
            change(Arc::make_mut(table));
            if self.document().objects().get(*id) != Some(&object) {
                self.replace_object(object)?;
            }
        }
        Ok(())
    }

    /// Gives tables a look copied from another, with the style that it
    /// follows, keeping what their cells have of their own.
    pub fn apply_table_look(
        &mut self,
        ids: &[NodeId],
        look: &TableStyle,
        follows: Option<StyleId>,
    ) -> Result<(), ModelError> {
        self.change_tables(ids, |table| {
            table.style = look.clone();
            table.follows = follows.map(NodeId::nonzero);
        })
    }

    /// Gives tables a table style, keeping what their cells have of their own,
    /// or without it (NEST-02).
    pub fn apply_table_style(
        &mut self,
        ids: &[NodeId],
        style: StyleId,
        clear: bool,
    ) -> Result<(), ModelError> {
        let style = self.table_style(style)?;
        self.change_tables(ids, |table| {
            wear(table, &style);
            if clear {
                table.clear_looks(table.whole());
            }
        })
    }

    /// Adds a table style with the look of a table, after the others, which
    /// the table follows from then on. Its name is `name` with the first number
    /// for `{number}` that no other style has, as "Table Style 1". The new
    /// style, or none when `id` is no table.
    pub fn create_table_style(
        &mut self,
        id: NodeId,
        name: &str,
    ) -> Result<Option<StyleId>, ModelError> {
        let Some(table) = self.settled_table(id) else {
            return Ok(None);
        };
        let style = self.add_table_style(name, table.style.clone())?;
        self.put_table(id, table, style)?;
        Ok(Some(style))
    }

    /// Adds a table style with a look, after the others, by a name as that of
    /// [`Self::create_table_style`].
    pub fn add_table_style(&mut self, name: &str, look: TableStyle) -> Result<StyleId, ModelError> {
        let id = self.new_id();
        self.change_table_styles(|styles| {
            let name = unused_name(name, |name| styles.by_name(name).is_some());
            styles.styles.push(TableStyleEntry { id, name, look });
            Ok(id)
        })
    }

    /// A table whose look has what most of its cells show.
    fn settled_table(&self, id: NodeId) -> Option<Table> {
        let ObjectKind::Table(table) = &self.document().objects().get(id)?.kind else {
            return None;
        };
        let mut table = Table::clone(table);
        settle_look(&mut table, self.document().styles());
        Some(table)
    }

    fn put_table(&mut self, id: NodeId, table: Table, style: StyleId) -> Result<(), ModelError> {
        self.change_tables(&[id], |own| {
            own.clone_from(&table);
            own.follows = Some(style.nonzero());
        })
    }

    /// Gives a table style the look of a table, as Redefine Style from
    /// Selection. The other tables that follow the style take what it has now,
    /// but for what was changed in them since (NEST-03). Those that are locked
    /// stay as they are.
    pub fn redefine_table_style(&mut self, style: StyleId, id: NodeId) -> Result<(), ModelError> {
        let old = self.table_style(style)?.look;
        let Some(table) = self.settled_table(id) else {
            return Ok(());
        };
        let new = table.style.clone();
        let number = Some(style.nonzero());
        let follows = |object: &Object| match &object.kind {
            ObjectKind::Table(table) => object.id != id && table.follows == number,
            _ => false,
        };
        let followers: Vec<Object> = (self.document().objects().iter())
            .filter(|object| !object.locked && follows(object))
            .cloned()
            .collect();
        self.change_table_styles(|styles| {
            for own in styles.styles.iter_mut().filter(|own| own.id == style) {
                own.look = new.clone();
            }
            Ok(())
        })?;
        self.put_table(id, table, style)?;
        for mut object in followers {
            if let ObjectKind::Table(table) = &mut object.kind {
                let table = Arc::make_mut(table);
                table.style = table.style.followed(&old, &new);
            }
            self.replace_object(object)?;
        }
        Ok(())
    }

    /// Renames a table style. Two styles cannot have one name.
    pub fn rename_table_style(&mut self, style: StyleId, name: &str) -> Result<(), ModelError> {
        let name = name.trim();
        self.table_style(style)?;
        self.change_table_styles(|styles| {
            let taken = |s: &TableStyleEntry| s.id != style && &*s.name == name;
            if name.is_empty() || styles.iter().any(taken) {
                return Err(ModelError::DuplicateStyleName(name.to_owned()));
            }
            for own in styles.styles.iter_mut().filter(|own| own.id == style) {
                own.name = name.into();
            }
            Ok(())
        })
    }

    /// Moves the sample of a style to a place among the others, as a drag
    /// does.
    pub fn move_table_style(&mut self, style: StyleId, to: usize) -> Result<(), ModelError> {
        self.change_table_styles(|styles| {
            if let Some(from) = styles.styles.iter().position(|s| s.id == style) {
                // The style of new tables stays the same one.
                styles.default = styles.of_new_tables().map(|s| s.id);
                let entry = styles.styles.remove(from);
                let to = to.min(styles.styles.len());
                styles.styles.insert(to, entry);
            }
            Ok(())
        })
    }

    /// Makes a style the one that new tables take (NEST-05).
    pub fn set_default_table_style(&mut self, style: StyleId) -> Result<(), ModelError> {
        self.table_style(style)?;
        self.change_table_styles(|styles| {
            styles.default = Some(style);
            Ok(())
        })
    }

    /// Takes out a table style; the tables keep their look. The last one
    /// cannot go, as new tables take it.
    pub fn delete_table_style(&mut self, style: StyleId) -> Result<(), ModelError> {
        self.table_style(style)?;
        self.change_table_styles(|styles| {
            if styles.len() < 2 {
                return Err(ModelError::StyleInUse(style));
            }
            styles.styles.retain(|s| s.id != style);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::Frame;
    use crate::{Document, Editor, FontWeight};

    /// A document with two tables of three rows and columns, in the look of
    /// new tables, and the identifiers of its styles.
    fn two_tables() -> (Editor, NodeId, NodeId, Vec<StyleId>) {
        let mut editor = Editor::new(Document::new_word_processing());
        let styles = editor.document().table_styles();
        let ids = styles.iter().map(|s| s.id).collect();
        let mut table = Table::new(3, 3);
        styles.dress(&mut table, None);
        let kind = ObjectKind::Table(Arc::new(table));
        let mut add = || {
            let add = |edit: &mut Edit| {
                let id = edit.new_id();
                let frame = Frame::from_pt(0.0, 0.0, 216.0, 60.0);
                edit.add_object(Object::new(id, kind.clone(), frame))?;
                Ok(id)
            };
            editor.edit("Insert Table", add).unwrap()
        };
        let (a, b) = (add(), add());
        (editor, a, b, ids)
    }

    fn table(editor: &Editor, id: NodeId) -> Arc<Table> {
        match &editor.document().objects().get(id).unwrap().kind {
            ObjectKind::Table(table) => table.clone(),
            _ => unreachable!(),
        }
    }

    fn change(editor: &mut Editor, id: NodeId, change: impl Fn(&mut Table)) {
        let change = |edit: &mut Edit| edit.change_tables(&[id], &change);
        editor.edit("Change", change).unwrap();
    }

    /// The style of a table.
    fn style_of(editor: &Editor, id: NodeId) -> Option<StyleId> {
        let styles = editor.document().table_styles();
        styles.of_table(&table(editor, id)).map(|style| style.id)
    }

    fn sample(editor: &Editor, id: NodeId, (row, col): (u32, u32)) -> CharAttrs {
        let styles = editor.document().styles();
        let sample = crate::sample_at(&table(editor, id), row, col, styles);
        sample.runs().next().unwrap().attrs.clone()
    }

    /// PXV-14, TAB-04, NEST-04 (B-122-look-of-tables AC-25, AC-26).
    #[test]
    fn pxv_14_tab_04_tables_take_table_styles() {
        let (mut editor, a, b, styles) = two_tables();
        assert_eq!(styles.len(), 12);
        // A new table has the look of the first style, and follows it.
        assert_eq!(style_of(&editor, a), Some(styles[0]));
        assert_eq!(sample(&editor, a, (0, 1)).weight, Some(FontWeight::BOLD));
        assert_eq!(sample(&editor, a, (0, 1)).color, Some(Rgba::WHITE));
        assert!(sample(&editor, a, (1, 1)).is_empty());
        // Applying the blue style gives its fills and lines to every cell.
        let apply = |e: &mut Edit| e.apply_table_style(&[a], styles[2], false);
        editor.edit("Table Style", apply).unwrap();
        let blue = editor.document().table_styles().get(styles[2]).cloned();
        let blue = blue.unwrap().look;
        assert_eq!(table(&editor, a).style, blue);
        // Copy and Paste Style pass the look to another table.
        let paste = |e: &mut Edit| e.apply_table_look(&[b], &blue, Some(styles[2]));
        editor.edit("Paste Table Style", paste).unwrap();
        assert_eq!(table(&editor, b).style, blue);
        assert_eq!(style_of(&editor, b), Some(styles[2]));
        // Create Style adds one with the look of a table, named with the first
        // free number, and the table follows it.
        let striped = Some(Rgba::rgb(1, 2, 3));
        change(&mut editor, b, |table| table.style.alternating = striped);
        let create = |e: &mut Edit| e.create_table_style(b, "Table Style {number}");
        let made = editor.edit("Create Table Style", create).unwrap().unwrap();
        let entry = editor.document().table_styles().get(made).unwrap();
        assert_eq!(&*entry.name, "Table Style 1");
        assert_eq!(entry.look.alternating, striped);
        assert_eq!(style_of(&editor, b), Some(made));
        editor
            .edit("Rename", |e| e.rename_table_style(made, "Mine"))
            .unwrap();
        assert!(
            editor
                .edit("Rename", |e| e.rename_table_style(made, "Blue"))
                .is_err()
        );
        // Deleting it leaves the table its look.
        let look = table(&editor, b).style.clone();
        editor
            .edit("Delete", |e| e.delete_table_style(made))
            .unwrap();
        assert_eq!(editor.document().table_styles().len(), 12);
        assert_eq!(table(&editor, b).style, look);
        assert_eq!(style_of(&editor, b), None);
        editor.undo().unwrap();
        assert_eq!(style_of(&editor, b), Some(made));
    }

    /// NEST-02 (B-122-look-of-tables AC-27): a style leaves what the cells
    /// have of their own, unless it is asked to clear it.
    #[test]
    fn nest_02_a_style_keeps_or_clears_the_looks_of_the_cells() {
        let (mut editor, a, _, styles) = two_tables();
        let red = Rgba::rgb(255, 0, 0);
        change(&mut editor, a, |table| {
            table.set_cell_fill(1, 1, Some(desk_table::CellFill::Color(red)));
            let text = &mut table.cell_mut(1, 1).style.text;
            text.change_letters(|letters| letters.italic = Some(true));
        });
        let own = table(&editor, a).cell(1, 1).style.clone();
        let apply = |e: &mut Edit| e.apply_table_style(&[a], styles[3], false);
        editor.edit("Table Style", apply).unwrap();
        assert_eq!(table(&editor, a).cell(1, 1).style, own);
        let apply = |e: &mut Edit| e.apply_table_style(&[a], styles[3], true);
        editor.edit("Clear", apply).unwrap();
        assert!(!table(&editor, a).has_own_looks());
        assert_eq!(style_of(&editor, a), Some(styles[3]));
    }

    /// NEST-03: a locked table of the style stays as it is, as a locked object
    /// does when its style is redefined.
    #[test]
    fn nest_03_a_locked_table_does_not_follow_its_style() {
        let (mut editor, a, b, styles) = two_tables();
        let lock = |e: &mut Edit| e.lock_objects(&[b], true);
        editor.edit("Lock", lock).unwrap();
        let locked = table(&editor, b).clone();
        change(&mut editor, a, |table| {
            table.style.footer_fill = Some(Rgba::rgb(255, 0, 0))
        });
        let redefine = |e: &mut Edit| e.redefine_table_style(styles[0], a);
        editor.edit("Redefine", redefine).unwrap();
        assert_eq!(*table(&editor, b), *locked);
    }

    /// NEST-03 (B-122-look-of-tables AC-28): Redefine Style from Selection
    /// takes what most cells of each part show, the table looks as it did, and
    /// the others that follow the style change, but for what is their own.
    #[test]
    fn nest_03_the_tables_of_a_style_follow_it() {
        let (mut editor, a, b, styles) = two_tables();
        let (red, green) = (Rgba::rgb(255, 0, 0), Rgba::rgb(0, 255, 0));
        change(&mut editor, b, |table| {
            table.style.footer_fill = Some(green)
        });
        change(&mut editor, a, |table| {
            for col in 0..3 {
                table.set_cell_fill(0, col, Some(desk_table::CellFill::Color(red)));
                let text = &mut table.cell_mut(0, col).style.text;
                text.change_letters(|letters| {
                    letters.color = Some(Rgba::BLACK);
                    letters.weight = Some(FontWeight::NORMAL);
                    letters.italic = Some(true);
                });
            }
            for (row, col) in table.whole().cells() {
                let text = &mut table.cell_mut(row, col).style.text;
                text.change_letters(|letters| {
                    letters.font_size = Some(Length::from_points(14));
                });
            }
            let text = &mut table.cell_mut(2, 2).style.text;
            text.change_letters(|letters| letters.weight = Some(FontWeight::BOLD));
        });
        let shown = |editor: &Editor, id| {
            let table = table(editor, id);
            let look = cell_text::table_look(&table.style, false).1;
            let whole = table.whole();
            (whole.cells())
                .map(|cell| {
                    let mut letters = look.clone();
                    letters.merge(&sample(editor, id, cell));
                    (letters, table.cell_fill(cell.0, cell.1))
                })
                .collect::<Vec<_>>()
        };
        let before = shown(&editor, a);
        editor
            .edit("Redefine", |e| e.redefine_table_style(styles[0], a))
            .unwrap();
        assert_eq!(shown(&editor, a), before);
        let look = &editor
            .document()
            .table_styles()
            .get(styles[0])
            .unwrap()
            .look;
        assert_eq!(look.header_row_fill, Some(red));
        assert_eq!(look.texts.header_row, PartText::PLAIN);
        assert_eq!(look.font_size, 14_000);
        // What is not part of the look of a table stays of the cells.
        let own = table(&editor, a);
        assert_eq!(own.style, *look);
        let own = |row, col| own.cell(row, col).style.text.letters().clone();
        let italic = CharAttrs {
            italic: Some(true),
            ..CharAttrs::default()
        };
        assert_eq!(own(0, 1), italic);
        assert!(own(1, 1).is_empty());
        assert_eq!(own(2, 2).weight, Some(FontWeight::BOLD));
        let other = table(&editor, b);
        assert_eq!(other.style.header_row_fill, Some(red));
        assert_eq!(other.style.font_size, 14_000);
        assert_eq!(other.style.footer_fill, Some(green));
        // One step takes all of it back.
        editor.undo().unwrap();
        assert_ne!(table(&editor, b).style.header_row_fill, Some(red));
    }

    /// NEST-05 (B-122-look-of-tables AC-29): the style of new tables, which
    /// stays the same one when the samples move.
    #[test]
    fn nest_05_new_tables_take_the_default_style() {
        let (mut editor, _, _, styles) = two_tables();
        let new = |editor: &Editor| {
            let mut table = Table::new(2, 2);
            editor.document().table_styles().dress(&mut table, None);
            table.follows.map(NodeId::from_nonzero)
        };
        editor
            .edit("Move", |e| e.move_table_style(styles[0], 5))
            .unwrap();
        let place = |id| {
            let styles = editor.document().table_styles();
            styles.iter().position(|style| style.id == id)
        };
        assert_eq!((place(styles[0]), place(styles[1])), (Some(5), Some(0)));
        assert_eq!(new(&editor), Some(styles[0]));
        editor
            .edit("Default", |e| e.set_default_table_style(styles[4]))
            .unwrap();
        assert_eq!(new(&editor), Some(styles[4]));
        // Deleted, the first one takes its place; the last one stays.
        for &id in &styles[1..] {
            editor.edit("Delete", |e| e.delete_table_style(id)).unwrap();
        }
        assert_eq!(new(&editor), Some(styles[0]));
        let last = |e: &mut Edit| e.delete_table_style(styles[0]);
        assert!(editor.edit("Delete", last).is_err());
    }

    /// NEST-04 (B-122-look-of-tables AC-30): a table copied to another document
    /// follows the style of the same name, which goes along when there is none.
    #[test]
    fn nest_04_a_copied_table_takes_its_style_along() {
        let (mut editor, a, _, styles) = two_tables();
        editor
            .edit("Rename", |e| e.rename_table_style(styles[0], "Mine"))
            .unwrap();
        let object = editor.document().objects().get(a).unwrap().clone();
        let mut other = Editor::new(Document::new_word_processing());
        for _ in 0..2 {
            let adopt = |e: &mut Edit| {
                e.adopt_object_styles(editor.document(), std::slice::from_ref(&object))
            };
            let adopted = other.edit("Paste", adopt).unwrap();
            let ObjectKind::Table(table) = &adopted[0].kind else {
                unreachable!()
            };
            let styles = other.document().table_styles();
            assert_eq!(styles.len(), 13);
            let style = styles.get(NodeId::from_nonzero(table.follows.unwrap()));
            assert_eq!(&*style.unwrap().name, "Mine");
        }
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

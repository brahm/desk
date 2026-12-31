// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The custom formats of the cells of a document (PXV-18, TAB-31): Create
//! Custom Format in the Data Format menu of Pages 15.4 keeps one under a
//! name, which the menu then lists; Edit Custom Format changes, renames,
//! moves or deletes it. As the owner's Mac showed on 2026-11-21, changing
//! or renaming a format changes it in every cell that has it, and
//! deleting it gives those cells the Automatic format.

use std::sync::Arc;

use crate::error::ModelError;
use crate::table::{CustomFormat, Format};
use crate::transaction::Edit;
use crate::{Object, ObjectKind};

impl crate::Document {
    /// The custom formats, in the order of the Data Format menu.
    pub fn custom_formats(&self) -> &[CustomFormat] {
        &self.text_settings().custom_formats
    }
}

impl Edit {
    /// Sets the custom formats.
    pub fn set_custom_formats(&mut self, formats: Vec<CustomFormat>) -> Result<(), ModelError> {
        let settings = crate::TextSettings {
            custom_formats: formats,
            ..self.document().text_settings().clone()
        };
        self.set_text_settings(settings)
    }

    /// Keeps a custom format: in place of the one at `index`, or after the
    /// others. Where it is.
    pub fn save_custom_format(
        &mut self,
        index: Option<usize>,
        format: CustomFormat,
    ) -> Result<usize, ModelError> {
        let mut formats = self.document().custom_formats().to_vec();
        let at = match index {
            Some(i) if i < formats.len() => {
                let old = std::mem::replace(&mut formats[i], format.clone());
                self.reformat(&old, &Format::Custom(format))?;
                i
            }
            _ => {
                formats.push(format);
                formats.len() - 1
            }
        };
        self.set_custom_formats(formats)?;
        Ok(at)
    }

    /// Moves the custom format at `index` one place up, or down when
    /// `down`, in the menu. Where it is.
    pub fn move_custom_format(&mut self, index: usize, down: bool) -> Result<usize, ModelError> {
        let mut formats = self.document().custom_formats().to_vec();
        let to = if down {
            index + 1
        } else {
            index.wrapping_sub(1)
        };
        if index >= formats.len() || to >= formats.len() {
            return Ok(index);
        }
        formats.swap(index, to);
        self.set_custom_formats(formats)?;
        Ok(to)
    }

    /// Takes out a custom format; the cells and the labels that have it take
    /// the Automatic format.
    pub fn delete_custom_format(&mut self, index: usize) -> Result<(), ModelError> {
        let mut formats = self.document().custom_formats().to_vec();
        if index < formats.len() {
            let old = formats.remove(index);
            self.reformat(&old, &Format::Automatic)?;
        }
        self.set_custom_formats(formats)
    }

    /// Gives the cells of every table, and the labels of every chart, that have
    /// the custom format `old` the format `new`.
    fn reformat(&mut self, old: &CustomFormat, new: &Format) -> Result<(), ModelError> {
        let old = Format::Custom(old.clone());
        let objects: Vec<Object> = self.document().objects().iter().cloned().collect();
        for mut object in objects {
            if reformat_object(&mut object, &old, new) {
                self.replace_object(object)?;
            }
        }
        Ok(())
    }
}

/// Gives what has a format in an object another one. Whether any had it.
fn reformat_object(object: &mut Object, old: &Format, new: &Format) -> bool {
    match &mut object.kind {
        ObjectKind::Table(table) => {
            let cells = (0..table.rows()).flat_map(|r| (0..table.cols()).map(move |c| (r, c)));
            let own: Vec<(u32, u32)> = cells
                .filter(|(r, c)| table.cell(*r, *c).format == *old)
                .collect();
            for (r, c) in &own {
                Arc::make_mut(table).cell_mut(*r, *c).format = new.clone();
            }
            !own.is_empty()
        }
        ObjectKind::Chart(chart) => {
            let mut changed = (**chart).clone();
            let mut any = false;
            for style in changed.number_styles_mut() {
                if style.format.as_ref() == Some(old) {
                    style.format = Some(new.clone()).filter(|format| *format != Format::Automatic);
                    any = true;
                }
            }
            if any {
                *chart = Arc::new(changed);
            }
            any
        }
        ObjectKind::Group(members) => {
            let mut own = members.to_vec();
            let mut any = false;
            for member in &mut own {
                any |= reformat_object(member, old, new);
            }
            if any {
                *members = own.into();
            }
            any
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::table::CustomFormat;
    use crate::{Document, Editor};

    fn format(name: &str, pattern: &str) -> CustomFormat {
        CustomFormat {
            name: name.into(),
            pattern: pattern.into(),
        }
    }

    #[test]
    fn t122_a_custom_format_changes_in_the_labels_of_charts() {
        // C5-chart-panes AC-14. T122.
        use crate::table::Format;
        use crate::{Chart, Frame, Object, ObjectKind};
        let mut editor = Editor::new(Document::new_page_layout());
        let cups = format("Cups", "0 \"c\"");
        let mut chart = Chart::new(crate::chart::ChartKind::Column);
        chart.value_axis.number.format = Some(Format::Custom(cups.clone()));
        chart.series[1].labels.number.format = Some(Format::Custom(cups.clone()));
        let id = editor
            .edit("Insert", |e| {
                let frame = Frame::from_pt(0.0, 0.0, 300.0, 200.0);
                let own = Object::new(e.new_id(), ObjectKind::Chart(chart.into()), frame);
                let group = ObjectKind::Group(vec![own].into());
                let group = Object::new(e.new_id(), group, frame);
                let id = group.id;
                e.save_custom_format(None, cups)?;
                e.add_object(group)?;
                Ok(id)
            })
            .unwrap();
        let formats = |editor: &Editor| {
            let object = editor.document().objects().get(id).unwrap();
            let ObjectKind::Group(members) = &object.kind else {
                panic!("no group");
            };
            let ObjectKind::Chart(chart) = &members[0].kind else {
                panic!("no chart");
            };
            let series = chart.series[1].labels.number.format.clone();
            [chart.value_axis.number.format.clone(), series]
        };
        let glasses = format("Glasses", "0.0 \"g\"");
        editor
            .edit("Edit Custom Format", |e| {
                e.save_custom_format(Some(0), glasses.clone())
            })
            .unwrap();
        let new = Some(Format::Custom(glasses));
        assert_eq!(formats(&editor), [new.clone(), new.clone()]);
        editor
            .edit("Delete Custom Format", |e| e.delete_custom_format(0))
            .unwrap();
        assert_eq!(formats(&editor), [None, None]);
        editor.undo().unwrap();
        assert_eq!(formats(&editor), [new.clone(), new]);
    }

    #[test]
    fn pxv_18_tab_31_custom_formats_are_kept_changed_moved_and_deleted() {
        let mut editor = Editor::new(Document::new_word_processing());
        assert!(editor.document().custom_formats().is_empty());
        let kg = format("Kilograms", "#,##0.0 \"kg\"");
        let day = format("Day", "dd/MM");
        editor
            .edit("Create Custom Format", |e| {
                e.save_custom_format(None, kg.clone())?;
                e.save_custom_format(None, day.clone())
            })
            .unwrap();
        assert_eq!(
            editor.document().custom_formats(),
            [kg.clone(), day.clone()]
        );
        // Edit Custom Format renames one in its place.
        let grams = format("Grams", "0 \"g\"");
        let at = editor
            .edit("Edit Custom Format", |e| {
                e.save_custom_format(Some(0), grams.clone())
            })
            .unwrap();
        assert_eq!(at, 0);
        assert_eq!(
            editor.document().custom_formats(),
            [grams.clone(), day.clone()]
        );
        // Moving one down, and past the end, which does nothing.
        let at = editor
            .edit("Move", |e| e.move_custom_format(0, true))
            .unwrap();
        assert_eq!(at, 1);
        assert_eq!(
            editor.document().custom_formats(),
            [day.clone(), grams.clone()]
        );
        editor
            .edit("Move", |e| e.move_custom_format(1, true).map(|_| ()))
            .unwrap();
        assert_eq!(editor.document().custom_formats(), [day.clone(), grams]);
        editor
            .edit("Delete", |e| e.delete_custom_format(1))
            .unwrap();
        assert_eq!(editor.document().custom_formats(), [day]);
        editor.undo().unwrap();
        assert_eq!(editor.document().custom_formats().len(), 2);
    }

    #[test]
    fn tab_31_a_format_changes_in_its_cells_and_deleting_it_makes_them_automatic() {
        use crate::table::Format;
        use crate::{Frame, Object, ObjectKind, Table};
        use std::sync::Arc;
        let mut editor = Editor::new(Document::new_word_processing());
        let kilo = format("Kilo", "#,##0.00K \" kg\"");
        let id = editor
            .edit("Create Custom Format", |e| {
                e.save_custom_format(None, kilo.clone())?;
                let mut table = Table::new(3, 2);
                table.cell_mut(1, 1).format = Format::Custom(kilo.clone());
                table.cell_mut(2, 1).format = Format::Custom(kilo.clone());
                let id = e.new_id();
                e.add_object(Object::new(
                    id,
                    ObjectKind::Table(Arc::new(table)),
                    Frame::from_pt(0.0, 0.0, 200.0, 60.0),
                ))?;
                Ok(id)
            })
            .unwrap();
        let formats = |editor: &Editor| match &editor.document().objects().get(id).unwrap().kind {
            ObjectKind::Table(t) => (t.cell(1, 1).format.clone(), t.cell(2, 1).format.clone()),
            _ => unreachable!(),
        };
        // Editing and renaming it changes it in every cell, under the new
        // name, as Pages 15.4 does.
        let weight = format("Weight", "#,##0.00K \" kg net\"");
        editor
            .edit("Edit Custom Format", |e| {
                e.save_custom_format(Some(0), weight.clone()).map(|_| ())
            })
            .unwrap();
        let custom = Format::Custom(weight);
        assert_eq!(formats(&editor), (custom.clone(), custom));
        // Deleting it gives the cells the Automatic format.
        editor
            .edit("Delete", |e| e.delete_custom_format(0))
            .unwrap();
        assert_eq!(formats(&editor), (Format::Automatic, Format::Automatic));
        assert!(editor.document().custom_formats().is_empty());
    }
}

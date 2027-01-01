// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copy as PDF of a chart (B-304, NS-1165): a picture of the chart as it is now,
//! that stays sharp at any size.

use desk_model::ObjectKind;
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::objects::find;
use super::{TextEditor, copies, forget_copied_text};

impl TextEditor {
    /// Puts the selected chart on the clipboard as a PDF as large as its frame,
    /// and as PNG for the programs that take none. A paste gives a picture.
    pub(crate) fn copy_chart_as_pdf(&self) {
        let list = {
            let (state, selected) = (self.state.borrow(), self.selected_objects());
            let [id] = selected[..] else { return };
            match find(&state.layout, id) {
                Some((_, placed)) if matches!(placed.object.kind, ObjectKind::Chart(_)) => {
                    desk_render::DisplayList::of_object(&placed)
                }
                _ => return,
            }
        };
        let pictures = desk_render::Painter::new().and_then(|mut painter| {
            let about = desk_model::Metadata::default();
            let pdf = painter.pdf_bytes(std::slice::from_ref(&list), &about)?;
            Ok((pdf, crate::export::object_png(&mut painter, &list)))
        });
        let (pdf, png) = match pictures {
            Ok(pictures) => pictures,
            Err(error) => {
                glib::g_warning!("desk", "cannot draw the chart: {error}");
                self.view.area().error_bell();
                return;
            }
        };
        let of_type = |media_type, bytes| {
            gdk::ContentProvider::for_bytes(media_type, &glib::Bytes::from_owned(bytes))
        };
        let mut content = vec![of_type("application/pdf", pdf)];
        content.extend(png.map(|png| of_type("image/png", png)));
        let content = gdk::ContentProvider::new_union(&content);
        if let Err(error) = self.view.area().clipboard().set_content(Some(&content)) {
            glib::g_warning!("desk", "cannot copy the chart: {error}");
            return;
        }
        // A paste gives the picture, and not what was copied before.
        copies::forget_copied_objects();
        forget_copied_text();
    }
}

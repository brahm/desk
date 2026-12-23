// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Replace of the Image, Movie and 3D Object tabs of Pages 15.4 (B-089):
//! another file for the selected object, which keeps its place on the
//! page.

use adw::prelude::*;
use gtk::gio;

use crate::formatting::EditorOf;
use crate::i18n::tr;

/// What the file replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replaced {
    /// A picture or a PDF.
    Picture,
    /// A movie or a sound.
    Media,
    /// A 3D object.
    Model,
}

/// The Replace button of a tab of the Inspector.
fn button(editor: EditorOf, replaced: Replaced) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(tr("Replace…"))
        .tooltip_text(tr("Another file, in the same place"))
        .valign(gtk::Align::Center)
        .build();
    button.connect_clicked(move |button| choose(button, editor.clone(), replaced));
    button
}

/// The row with the Replace button of a tab of compact rows.
pub fn compact_row(editor: EditorOf, replaced: Replaced) -> crate::compact::ActionRow {
    let row = crate::compact::ActionRow::builder()
        .title(tr("File"))
        .build();
    row.add_suffix(&button(editor, replaced));
    row
}

/// The row with the Replace button of a tab.
pub fn row(editor: EditorOf, replaced: Replaced) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(tr("File"))
        .subtitle_lines(1)
        .css_classes(["property"])
        .build();
    row.add_suffix(&button(editor, replaced));
    row
}

/// What the row says under File: the name of the file, or its kind when the
/// document does not say the name. It is markup, as a caption is.
pub fn said(name: Option<&str>, extension: &str) -> gtk::glib::GString {
    name.map_or_else(
        || extension.to_uppercase().into(),
        gtk::glib::markup_escape_text,
    )
}

/// Asks for the file, and replaces the file of the selected object with
/// it; says so when it cannot be read. Replace Image… of the context menu
/// of an image runs it too, from the window.
pub(crate) fn choose(widget: &impl IsA<gtk::Widget>, editor: EditorOf, replaced: Replaced) {
    let filters = match replaced {
        Replaced::Picture => crate::bullet_pictures::document_picture_filters(false),
        Replaced::Media => {
            let media = gtk::FileFilter::new();
            media.set_name(Some(&tr("Movies and Sounds")));
            for kind in ["video/*", "audio/*"] {
                media.add_mime_type(kind);
            }
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&media);
            filters
        }
        Replaced::Model => {
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&crate::bullet_pictures::model_filter());
            filters
        }
    };
    let dialog = gtk::FileDialog::builder()
        .title(match replaced {
            Replaced::Picture => tr("Replace the Image"),
            Replaced::Media => tr("Replace the Movie or Sound"),
            Replaced::Model => tr("Replace the 3D Object"),
        })
        .modal(true)
        .filters(&filters)
        .build();
    let parent = widget.root().and_downcast::<gtk::Window>();
    let window = parent.clone();
    dialog.open(parent.as_ref(), gio::Cancellable::NONE, move |result| {
        let (Some(editor), Ok(file)) = (editor(), result) else {
            return;
        };
        let read = match replaced {
            Replaced::Picture => crate::bullet_pictures::document_picture_from_file(&file)
                .map(|picture| editor.replace_picture(picture)),
            Replaced::Media => crate::bullet_pictures::media_from_file(&file)
                .map(|media| editor.replace_media(media)),
            Replaced::Model => crate::bullet_pictures::model_from_file(&file)
                .map(|model| editor.replace_model(model)),
        };
        if read.is_none() {
            let name = file
                .basename()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let alert = adw::AlertDialog::new(
                Some(&tr("Cannot open {name}").replace("{name}", &name)),
                Some(&match replaced {
                    Replaced::Picture => tr("The file is not an image that Desk can read."),
                    Replaced::Media => tr("The file is not a movie or sound that Desk can read."),
                    Replaced::Model => tr("The file is not a 3D object that Desk can read."),
                }),
            );
            alert.add_response("close", &tr("_Close"));
            alert.present(window.as_ref());
        }
    });
}

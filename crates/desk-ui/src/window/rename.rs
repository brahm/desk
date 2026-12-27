// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A click on the title of the window renames the document, as decided
//! for interface B on 14/11/2026: the file in its folder, keeping its
//! extension, or the name that Save offers for a document never saved.
//! Move To takes the file to another folder in the same way.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use super::{DocumentWindow, display_name, remember_recent};
use crate::i18n::tr;

/// The file that a document gets when renamed to `name`, in the same
/// folder and with the same extension; none when the name is empty or
/// would leave the folder.
pub(super) fn renamed(path: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\0']) || name == "." || name == ".." {
        return None;
    }
    let file = match path.extension() {
        Some(extension) => format!("{name}.{}", extension.to_string_lossy()),
        None => name.to_owned(),
    };
    Some(path.with_file_name(file))
}

impl DocumentWindow {
    /// Makes a click on the title open the Rename popover, and adds the
    /// `rename` action that opens it from the keyboard.
    pub(super) fn add_rename(self: &Rc<Self>) {
        let entry = gtk::Entry::builder()
            .activates_default(true)
            .hexpand(true)
            .build();
        crate::formatting::labelled(&entry, &tr("Name"));
        let button = gtk::Button::builder()
            .label(tr("_Rename"))
            .use_underline(true)
            .css_classes(["suggested-action"])
            .build();
        let row = gtk::Box::builder()
            .spacing(6)
            .margin_start(6)
            .margin_end(6)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        row.append(&entry);
        row.append(&button);
        let popover = gtk::Popover::builder().child(&row).build();
        popover.set_default_widget(Some(&button));
        popover.set_parent(&self.title);
        // The title keeps no child of its own when it goes.
        let child = popover.clone();
        self.title.connect_destroy(move |_| child.unparent());
        self.title.set_tooltip_text(Some(&tr("Rename")));

        let open = {
            let weak = Rc::downgrade(self);
            let popover = popover.downgrade();
            let entry = entry.downgrade();
            move || {
                let (Some(this), Some(popover), Some(entry)) =
                    (weak.upgrade(), popover.upgrade(), entry.upgrade())
                else {
                    return;
                };
                if this.editor().is_none() {
                    return;
                }
                let stem = this
                    .path
                    .borrow()
                    .as_deref()
                    .and_then(Path::file_stem)
                    .map_or_else(
                        || this.name.borrow().clone(),
                        |s| s.to_string_lossy().into_owned(),
                    );
                entry.set_text(&stem);
                popover.popup();
                entry.grab_focus();
                entry.select_region(0, -1);
            }
        };
        let open = Rc::new(open);
        let click = gtk::GestureClick::new();
        {
            let open = open.clone();
            click.connect_released(move |gesture, presses, _, _| {
                if presses == 1 {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    open();
                }
            });
        }
        self.title.add_controller(click);
        let action = gio::SimpleAction::new("rename", None);
        action.connect_activate(move |_, _| open());
        self.actions.add_action(&action);

        let rename = {
            let weak = Rc::downgrade(self);
            let popover = popover.downgrade();
            let entry = entry.downgrade();
            move || {
                let (Some(this), Some(popover), Some(entry)) =
                    (weak.upgrade(), popover.upgrade(), entry.upgrade())
                else {
                    return;
                };
                let name = entry.text().trim().to_owned();
                let path = this.path.borrow().clone();
                match path {
                    None if !name.is_empty() => {
                        *this.name.borrow_mut() = name;
                        popover.popdown();
                        this.refresh();
                    }
                    Some(path) => match renamed(&path, &name) {
                        Some(new) => {
                            if this.move_file(&path, &new, &tr("Cannot Rename")) {
                                popover.popdown();
                            }
                        }
                        None => this.window().error_bell(),
                    },
                    None => this.window().error_bell(),
                }
            }
        };
        let rename = Rc::new(rename);
        {
            let rename = rename.clone();
            button.connect_clicked(move |_| rename());
        }
        entry.connect_activate(move |_| rename());
    }

    /// File > Move To (W180, T200, S201): asks for a folder and moves the
    /// file of the document there, still open. A document never saved has
    /// no file to move, and is saved, as in iWork 16.0.
    pub(super) fn move_to_folder(self: &Rc<Self>) {
        let Some(path) = self.path.borrow().clone() else {
            self.save_as(|_| {});
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title(tr("Move To"))
            .accept_label(tr("_Move"))
            .modal(true)
            .build();
        if let Some(folder) = path.parent() {
            dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
        }
        let weak = Rc::downgrade(self);
        dialog.select_folder(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |result| {
                let folder = result.ok().and_then(|folder| folder.path());
                // The name as it is now, which the dialog leaves alone.
                if let (Some(this), Some(folder)) = (weak.upgrade(), folder)
                    && let Some(name) = path.file_name()
                {
                    this.move_file(&path, &folder.join(name), &tr("Cannot Move"));
                }
            },
        );
    }

    /// Moves the file of the document from `path` to `new`, with its
    /// versions, and says whether it is there. A failure is told under
    /// `failed`.
    fn move_file(self: &Rc<Self>, path: &Path, new: &Path, failed: &str) -> bool {
        if new == path {
            return true;
        }
        if new.exists() {
            let taken = tr("A file named {name} is already in the folder.");
            self.alert(failed, &taken.replace("{name}", &display_name(new)));
            return false;
        }
        // A write of the file on another thread ends first, and one that
        // has not started is not made under the old name (B-058).
        let mut file = self.writes.overtake();
        // What another program changed goes on being so under the new name.
        let changed = file.changed(path);
        // shortcut: the window waits for the copy to another disk, move on another thread when a document takes seconds to copy
        let moved = crate::versions::Store::for_document(path).renaming(path, new);
        if moved.is_ok() && !changed {
            // A copy on another disk has a time of its own.
            file.seen = super::Seen::of(new);
        }
        drop(file);
        let there = match moved {
            Ok(()) => {
                self.renamed_to(new);
                true
            }
            Err(error) => {
                self.alert(failed, error.message());
                false
            }
        };
        // In the place of the write that was not made.
        self.schedule_autosave();
        there
    }

    /// Follows the file of the document to its new name, without saving.
    fn renamed_to(&self, path: &Path) {
        *self.path.borrow_mut() = Some(path.to_owned());
        *self.name.borrow_mut() = display_name(path);
        if let Some(editor) = self.editor() {
            editor.set_file_name(&self.file());
            editor.refresh_fields();
        }
        remember_recent(path);
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_document_keeps_its_folder_and_extension() {
        let path = Path::new("/home/a/Letter.odt");
        assert_eq!(
            renamed(path, " Report "),
            Some(PathBuf::from("/home/a/Report.odt"))
        );
        assert_eq!(renamed(path, ""), None);
        assert_eq!(renamed(path, "a/b"), None);
        assert_eq!(renamed(path, ".."), None);
        assert_eq!(
            renamed(Path::new("/home/a/notes"), "todo"),
            Some(PathBuf::from("/home/a/todo"))
        );
    }

    #[test]
    fn a_save_that_waits_when_the_file_moves_is_asked_for_again() {
        // Review of the pull request of Move To: a save that had not
        // started was dropped, and the last change stayed out of the file
        // until the next one.
        const OPENER: crate::Opener = crate::Opener {
            filters: &[],
            open: |_, _| Err(crate::OpenError::Failed(String::new())),
            saves: ("OpenDocument Text", "odt"),
            save: |_, _, _| Err(String::new()),
            objects: None,
            word: None,
            epub: None,
            merge_tables: None,
            template: None,
        };
        const PAGES: crate::Profile = crate::Profile {
            files: Some(&OPENER),
            ..crate::profile::tests::profile("Pages", crate::ContainerKind::Pages)
        };
        let found = crate::with_gtk(|| {
            let _ = adw::init();
            let app = adw::Application::builder()
                .application_id("br.com.brahm.Desk.MoveTest")
                .flags(gio::ApplicationFlags::NON_UNIQUE)
                .build();
            let _ = app.register(gio::Cancellable::NONE);
            let folder = std::env::temp_dir().join(format!("desk-moved-{}", std::process::id()));
            std::fs::create_dir_all(folder.join("Trips")).unwrap();
            let (from, to) = (folder.join("Letter.odt"), folder.join("Trips/Letter.odt"));
            std::fs::write(&from, "the letter").unwrap();
            let document = DocumentWindow::new_window(&app, &PAGES);
            document.new_from_blank();
            *document.path.borrow_mut() = Some(from.clone());
            // The save of the last change has left the timer, and waits
            // for its turn to write.
            if let Some(source) = document.autosave_source.borrow_mut().take() {
                source.remove();
            }
            let moved = document.move_file(&from, &to, "Cannot Move");
            let source = document.autosave_source.borrow_mut().take();
            let asked = source.is_some();
            if let Some(source) = source {
                source.remove();
            }
            document.window().destroy();
            std::fs::remove_dir_all(&folder).unwrap();
            (moved, asked)
        });
        match found {
            Some(found) => assert_eq!(found, (true, true)),
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }
}

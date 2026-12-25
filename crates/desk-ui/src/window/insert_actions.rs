// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The actions of the Insert menu, of a mail merge and of the pages.

use super::*;

impl DocumentWindow {
    /// The breaks, the fields, the notes, the links, the bookmarks and the
    /// tables of contents.
    pub(super) fn add_insert_actions(self: &Rc<Self>) {
        for (name, kind) in [
            ("add-page", BreakKind::Page),
            ("insert-page-break", BreakKind::Page),
            ("insert-column-break", BreakKind::Column),
            ("insert-layout-break", BreakKind::Layout),
            ("insert-section-break", BreakKind::Section),
        ] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.insert_break(kind);
                }
            });
            self.actions.add_action(&action);
        }

        for (name, kind) in [
            ("insert-page-number", FieldKind::PageNumber),
            ("insert-page-count", FieldKind::PageCount),
            ("insert-date", FieldKind::Date),
            ("insert-file-name", FieldKind::FileName),
        ] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.insert_field(editor.new_field(kind));
                }
            });
            self.actions.add_action(&action);
        }

        let linked = gio::SimpleAction::new("open-linked", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        linked.connect_activate(move |_, link| {
            if let (Some(this), Some(link)) = (weak.upgrade(), link.and_then(|l| l.str())) {
                this.open_linked(link);
            }
        });
        self.actions.add_action(&linked);

        let note = gio::SimpleAction::new("insert-note", None);
        let weak = Rc::downgrade(self);
        note.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.insert_note();
            }
        });
        self.actions.add_action(&note);
        // From note to note, each of which the Inspector shows (EST-15).
        for (name, forward) in [("next-note", true), ("previous-note", false)] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    editor.go_to_note(forward);
                }
            });
            self.actions.add_action(&action);
        }

        // Tables of contents, links and bookmarks (EST-22, EST-25,
        // EST-26).
        let structure: [(&str, EditorAction); 3] = [
            ("insert-toc", TextEditor::insert_table_of_contents),
            ("update-toc", TextEditor::update_tables_of_contents),
            ("insert-bookmark", TextEditor::insert_bookmark),
        ];
        for (name, run) in structure {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    run(&editor);
                }
            });
            self.actions.add_action(&action);
        }

        // Add Link and Edit Link open the popover of the link beside it
        // (B-169 AC-13).
        for name in ["insert-link", "edit-link", "remove-link"] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                if name == "remove-link" {
                    editor.set_link("");
                    return;
                }
                if !editor.has_link() {
                    editor.insert_link();
                }
                if let Some(at) = editor.selection_in_area() {
                    this.inspector.show_link(this.view.area(), &at);
                }
            });
            self.actions.add_action(&action);
        }

        // A table of contents of the document, of its section or up to
        // the next table (W100).
        let toc = gio::SimpleAction::new("insert-toc-in", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        toc.connect_activate(move |_, parameter| {
            let scope = match parameter.and_then(|p| p.str()) {
                Some("section") => desk_model::TocScope::Section,
                Some("next") => desk_model::TocScope::NextTable,
                _ => desk_model::TocScope::Document,
            };
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.insert_table_of_contents_in(scope);
            }
        });
        self.actions.add_action(&toc);
    }

    /// The fields of a mail merge, and Merge (MAL-01, MAL-04, MAL-07).
    pub(super) fn add_merge_actions(self: &Rc<Self>) {
        // Merge fields of a recipient or of the sender (MAL-07).
        for (name, sender) in [("insert-merge-field", false), ("insert-sender-field", true)] {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, field| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor())
                    && let Some(field) = field.and_then(|f| f.str())
                {
                    editor.insert_merge_field(field, sender);
                }
            });
            self.actions.add_action(&action);
        }
        // Merge, which opens a new document with a copy for each record
        // (MAL-04).
        let merge = gio::SimpleAction::new("mail-merge", None);
        let weak = Rc::downgrade(self);
        merge.connect_activate(move |_, _| {
            // The contacts of the desktop and the person's own card come
            // first, away from the window.
            let weak = weak.clone();
            crate::desktop_contacts::with_cards(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.mail_merge();
                }
            });
        });
        self.actions.add_action(&merge);
        // Fills the sender fields with the person's own card (MAL-01).
        let own = gio::SimpleAction::new("field-merge-own-card", None);
        let weak = Rc::downgrade(self);
        own.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            let Some(editor) = this.editor() else {
                return;
            };
            let weak = Rc::downgrade(&this);
            editor.fill_sender_with_own_card(move |found| {
                if let (false, Some(this)) = (found, weak.upgrade()) {
                    let dialog = adw::AlertDialog::builder()
                        .heading(tr("No Card of Your Own"))
                        .body(tr("Contacts has no card with your name."))
                        .build();
                    dialog.add_response("close", &tr("_Close"));
                    dialog.present(Some(&this.window()));
                }
            });
        });
        self.actions.add_action(&own);
    }

    /// The columns and the numbers of the pages, the captured pages and the
    /// page templates.
    pub(super) fn add_page_actions(self: &Rc<Self>) {
        // The number of columns of the layout at the cursor, which keep
        // their gap (EST-07).
        let columns = gio::SimpleAction::new_stateful(
            "columns",
            Some(glib::VariantTy::INT32),
            &1i32.to_variant(),
        );
        let weak = Rc::downgrade(self);
        columns.connect_activate(move |action, count| {
            let (Some(this), Some(count)) = (weak.upgrade(), count.and_then(|c| c.get::<i32>()))
            else {
                return;
            };
            if let Some(editor) = this.editor() {
                let format = editor.format();
                let gap = crate::layout_pane::gap(&format.setup, &format.layout);
                let count = count.clamp(1, desk_model::MAX_COLUMNS as i32) as u8;
                let layout =
                    crate::layout_pane::with_columns(&format.setup, &format.layout, count, gap);
                if layout != format.layout || !editor.selection().is_empty() {
                    editor.set_columns("Columns", layout);
                }
                action.set_state(&i32::from(count).to_variant());
            }
        });
        self.actions.add_action(&columns);

        let auto = gio::SimpleAction::new("insert-auto-page-numbers", None);
        let weak = Rc::downgrade(self);
        auto.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = this.editor()
            {
                crate::auto_numbers::present(&this.window(), &editor);
            }
        });
        self.actions.add_action(&auto);

        // Captured pages of Pages '09 (EST-20).
        let captured = gio::SimpleAction::new("captured-pages", None);
        let weak = Rc::downgrade(self);
        captured.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = this.editor()
            {
                crate::captured_pages::present(&this.window(), &editor);
            }
        });
        self.actions.add_action(&captured);

        // Page templates of Pages 15.4 (W095).
        let templates = gio::SimpleAction::new("page-templates", None);
        let weak = Rc::downgrade(self);
        templates.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = this.editor()
            {
                crate::page_templates::present(&this.window(), &editor);
            }
        });
        self.actions.add_action(&templates);
        let reapply = gio::SimpleAction::new("reapply-page-template", None);
        let weak = Rc::downgrade(self);
        reapply.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.reapply_page_template();
            }
        });
        self.actions.add_action(&reapply);
        // Edit Page Templates asks first, as Pages 15.4 does (B-078).
        let edit_templates = gio::SimpleAction::new("edit-page-templates", None);
        let weak = Rc::downgrade(self);
        edit_templates.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.ask_edit_page_templates();
            }
        });
        self.actions.add_action(&edit_templates);
        let finish_templates = gio::SimpleAction::new("finish-page-templates", None);
        let weak = Rc::downgrade(self);
        finish_templates.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = this.editor()
            {
                editor.finish_page_templates();
                this.refresh();
            }
        });
        self.actions.add_action(&finish_templates);
    }
}

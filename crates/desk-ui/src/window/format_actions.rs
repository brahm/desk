// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formatting actions that the format bar of interface B ran and the
//! Format pane, the keyboard and Search Commands run now (INT-12, step 2
//! of window M+): the character style, the line spacing and the list of
//! text; the shadow,
//! reflection, placement and wrap of objects; Instant Alpha; and Show in
//! Inspector, which opens the Format level of the Inspector or one of its
//! tabs (INT-13).

use std::rc::Rc;

use adw::prelude::*;
use desk_model::{Anchor, LineSpacing, ObjectShadow, ParaAttrs, StyleFamily, Wrap};
use gtk::{gio, glib};

use super::{DocumentWindow, WINDOWS, when_shown};
use crate::editing::{Format, ObjectInfo, TextEditor};
use crate::formatting;
use crate::tr;

/// The formatting actions, which need a document.
pub(super) const FORMAT_BAR_ACTIONS: [&str; 29] = [
    "paragraph-style",
    "new-paragraph-style",
    "update-paragraph-style",
    "character-style",
    "new-character-style",
    "line-spacing",
    "list-style",
    "show-inspector",
    "inspector-tab",
    "object-shadow",
    "object-reflection",
    "object-placement",
    "object-wrap",
    "join-thread",
    "thread-place",
    "instant-alpha",
    "object-style",
    "update-object-style",
    "new-object-style",
    "default-object-style",
    "default-text-box",
    "rename-object-style",
    "delete-object-style",
    "apply-one-object-style",
    "apply-one-object-look",
    "redefine-one-object-style",
    "object-style-from-image",
    "rename-one-object-style",
    "delete-one-object-style",
];

/// How opaque a reflection starts, in percent, as Pages makes it.
const REFLECTION: u8 = 50;

/// The wrap that a target of `win.object-wrap` names.
fn wrap_of(name: &str) -> Option<Wrap> {
    Some(match name {
        "both" => Wrap::Both,
        "largest" => Wrap::Largest,
        "left" => Wrap::Left,
        "right" => Wrap::Right,
        "above-and-below" => Wrap::AboveAndBelow,
        "through" => Wrap::Through,
        "behind" => Wrap::Behind,
        "automatic" => Wrap::Automatic,
        _ => return None,
    })
}

/// The target of `win.object-wrap` for a wrap.
fn wrap_name(wrap: Wrap) -> &'static str {
    match wrap {
        Wrap::Both => "both",
        Wrap::Largest => "largest",
        Wrap::Left => "left",
        Wrap::Right => "right",
        Wrap::AboveAndBelow => "above-and-below",
        Wrap::Through => "through",
        Wrap::Behind => "behind",
        Wrap::Automatic => "automatic",
    }
}

/// The state of `win.line-spacing` for a line spacing: its percent, or
/// nothing for a spacing that the menu does not have.
fn spacing_name(spacing: LineSpacing) -> String {
    match spacing {
        LineSpacing::Multiple { percent } => percent.to_string(),
        _ => String::new(),
    }
}

impl DocumentWindow {
    pub(super) fn add_text_format_actions(self: &Rc<Self>) {
        self.add_phonetic_guide_actions();
        // A stateful action whose state follows the selection, and whose
        // change runs `apply` with the editor.
        fn stateful(
            this: &Rc<DocumentWindow>,
            name: &str,
            initial: glib::Variant,
            apply: impl Fn(&Rc<DocumentWindow>, &TextEditor, &glib::Variant) + 'static,
        ) {
            let parameter = (initial.type_() != glib::VariantTy::BOOLEAN).then(|| initial.type_());
            let action = gio::SimpleAction::new_stateful(name, parameter, &initial);
            let weak = Rc::downgrade(this);
            action.connect_change_state(move |action, value| {
                let (Some(this), Some(value)) = (weak.upgrade(), value) else {
                    return;
                };
                action.set_state(value);
                if let Some(editor) = this.editor() {
                    apply(&this, &editor, value);
                }
            });
            this.actions.add_action(&action);
        }

        stateful(
            self,
            "paragraph-style",
            (-1i32).to_variant(),
            |this, editor, value| {
                if let Some(style) = value
                    .get::<i32>()
                    .and_then(|i| this.inspector.text().paragraph_style(i))
                {
                    editor.set_paragraph_style(style);
                    editor.focus();
                }
            },
        );
        // The + of the menus of paragraph and character styles of the
        // Format pane, as in Pages 15.4 (STY-03), and Update beside the
        // paragraph style (STY-06).
        for (name, family) in [
            ("new-paragraph-style", StyleFamily::Paragraph),
            ("new-character-style", StyleFamily::Character),
        ] {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade()
                    && let Some(editor) = this.editor()
                {
                    this.drawer.new_style(&editor, family);
                }
            });
            self.actions.add_action(&action);
        }
        let update = gio::SimpleAction::new("update-paragraph-style", None);
        let weak = Rc::downgrade(self);
        update.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade()
                && let Some(editor) = this.editor()
                && let Some(style) = editor.format().style
            {
                this.drawer.redefine(&editor, style);
            }
        });
        self.actions.add_action(&update);
        stateful(
            self,
            "character-style",
            (-1i32).to_variant(),
            |this, editor, value| {
                if let Some(style) = value
                    .get::<i32>()
                    .and_then(|i| this.inspector.text().character_style(i))
                {
                    editor.set_character_style(style);
                    editor.focus();
                }
            },
        );
        stateful(
            self,
            "line-spacing",
            String::new().to_variant(),
            |_, editor, value| {
                if let Some(percent) = value.get::<String>().and_then(|v| v.parse::<u32>().ok()) {
                    editor.set_paragraph_attrs(
                        "Line Spacing",
                        &ParaAttrs {
                            line_spacing: Some(LineSpacing::Multiple { percent }),
                            ..ParaAttrs::default()
                        },
                    );
                    editor.focus();
                }
            },
        );
        stateful(
            self,
            "object-shadow",
            false.to_variant(),
            |_, editor, value| {
                let on = value.get::<bool>().unwrap_or(false);
                editor.style_objects("Shadow", move |style, _| {
                    style.shadow = on.then(ObjectShadow::default);
                });
            },
        );
        stateful(
            self,
            "object-reflection",
            false.to_variant(),
            |_, editor, value| {
                let on = value.get::<bool>().unwrap_or(false);
                editor.style_objects("Reflection", move |style, _| {
                    style.reflection = on.then_some(REFLECTION);
                });
            },
        );
        stateful(
            self,
            "object-placement",
            "floating".to_variant(),
            |_, editor, value| {
                editor.set_objects_inline(value.get::<String>().as_deref() == Some("inline"));
            },
        );
        stateful(
            self,
            "object-wrap",
            "both".to_variant(),
            |_, editor, value| {
                if let Some(wrap) = value.get::<String>().as_deref().and_then(wrap_of) {
                    editor.set_each_object("Text Wrap", |object, _| object.wrap = wrap);
                }
            },
        );

        // The thread of the selected text box, by its first box, and the
        // place of the box in it (PXV-13).
        stateful(self, "join-thread", "".to_variant(), |_, editor, value| {
            if let Some(head) = value.str() {
                editor.join_thread(head);
            }
        });
        stateful(self, "thread-place", "".to_variant(), |_, editor, value| {
            if let Some(place) = value.str().and_then(|v| v.parse().ok()) {
                editor.set_thread_place(place);
            }
        });

        let list = gio::SimpleAction::new("list-style", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        list.connect_activate(move |_, value| {
            if let (Some(this), Some(kind)) =
                (weak.upgrade(), value.and_then(|v| v.get::<String>()))
                && let Some(editor) = this.editor()
            {
                crate::lists_pane::set_list(&editor, &kind);
                editor.focus();
            }
        });
        self.actions.add_action(&list);

        let inspector = gio::SimpleAction::new("show-inspector", None);
        let weak = Rc::downgrade(self);
        inspector.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.inspector.show_level(crate::inspector::FORMAT);
                this.actions
                    .change_action_state("inspector", &true.to_variant());
            }
        });
        self.actions.add_action(&inspector);

        // A tab of the Inspector by its name, as Adjust Image opens the
        // Image tab.
        let tab = gio::SimpleAction::new("inspector-tab", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        tab.connect_activate(move |_, value| {
            if let (Some(this), Some(name)) =
                (weak.upgrade(), value.and_then(|v| v.get::<String>()))
            {
                if !this.inspector.show_tab(&name) {
                    this.inspector.show_level(crate::inspector::FORMAT);
                }
                this.actions
                    .change_action_state("inspector", &true.to_variant());
            }
        });
        self.actions.add_action(&tab);

        // The object styles (MOD-04, MOD-07): the style of the selected
        // object is the state, and choosing another applies it.
        stateful(
            self,
            "object-style",
            String::new().to_variant(),
            |_, editor, value| {
                if let Some(style) = value
                    .get::<String>()
                    .as_deref()
                    .and_then(crate::object_styles_pane::style_of_target)
                {
                    editor.apply_object_style(style);
                }
            },
        );
        /// A command on the style of the selected objects.
        type StyleCommand = fn(&TextEditor);
        let style_commands: [(&str, StyleCommand); 4] = [
            ("update-object-style", TextEditor::update_object_style),
            ("new-object-style", TextEditor::new_object_style),
            ("default-object-style", TextEditor::set_default_object_style),
            ("default-text-box", TextEditor::set_default_text_box),
        ];
        for (name, run) in style_commands {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    run(&editor);
                }
            });
            self.actions.add_action(&action);
        }
        /// A command on one of the object styles.
        type OneStyle = fn(&Rc<DocumentWindow>, &TextEditor, desk_model::StyleId);
        let apply: OneStyle = |_, editor, style| editor.apply_object_style(style);
        let only: OneStyle = |_, editor, style| editor.apply_object_look(style);
        let redefine: OneStyle = |_, editor, style| editor.redefine_object_style(style);
        let image: OneStyle = |this, _, style| this.object_style_from_image(style);
        let rename: OneStyle = |this, editor, style| this.rename_object_style(editor, style);
        let delete: OneStyle = |_, editor, style| editor.delete_object_style(style);
        // On the style of the selected object, and on the one whose menu
        // is open, which the target names. Apply is not `object-style`,
        // whose state would draw a radio button in the menu.
        for (name, of_target, run) in [
            ("rename-object-style", false, rename),
            ("delete-object-style", false, delete),
            ("apply-one-object-style", true, apply),
            ("apply-one-object-look", true, only),
            ("redefine-one-object-style", true, redefine),
            ("object-style-from-image", true, image),
            ("rename-one-object-style", true, rename),
            ("delete-one-object-style", true, delete),
        ] {
            let target = of_target.then_some(glib::VariantTy::STRING);
            let action = gio::SimpleAction::new(name, target);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, target| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                let style = match target.and_then(|t| t.get::<String>()) {
                    Some(target) => crate::object_styles_pane::style_of_target(&target),
                    None => editor.current_object_style(),
                };
                if let Some(style) = style {
                    run(&this, &editor, style);
                }
            });
            self.actions.add_action(&action);
        }

        let alpha = gio::SimpleAction::new("instant-alpha", None);
        let weak = Rc::downgrade(self);
        alpha.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.start_instant_alpha();
            }
        });
        self.actions.add_action(&alpha);
    }

    /// Puts the styles of the Format pane and the states of the
    /// formatting actions in step with the selection.
    pub(super) fn show_format_states(&self, editor: &TextEditor, format: &Format) {
        let character = editor.character_style();
        // The overrides take a look at every paragraph of the selection:
        // only the Inspector in sight needs them.
        let seen = format.style.is_some() && self.split.shows_sidebar();
        let overrides = if seen {
            editor.overrides()
        } else {
            Default::default()
        };
        self.inspector.show_styles(format, character, overrides);
        let info: Option<ObjectInfo> = editor
            .has_selected_objects()
            .then(|| editor.object_info())
            .flatten();
        let set =
            |name: &str, value: glib::Variant| formatting::set_state(&self.actions, name, value);
        set(
            "paragraph-style",
            self.inspector
                .text()
                .paragraph_index(format.style)
                .to_variant(),
        );
        set(
            "character-style",
            self.inspector
                .text()
                .character_index(character)
                .to_variant(),
        );
        set(
            "line-spacing",
            spacing_name(format.paragraph.line_spacing).to_variant(),
        );
        if let Some(info) = &info {
            let style = &info.object.style;
            set("object-shadow", style.shadow.is_some().to_variant());
            set("object-reflection", style.reflection.is_some().to_variant());
            let inline = info.object.anchor == Anchor::InText;
            set(
                "object-placement",
                if inline { "inline" } else { "floating" }.to_variant(),
            );
            set("object-wrap", wrap_name(info.object.wrap).to_variant());
        }
        let thread = editor.thread_place();
        let head = thread.as_ref().map(|t| t.head.get().to_string());
        set("join-thread", head.unwrap_or_default().to_variant());
        let place = thread.map(|t| t.place.to_string());
        set("thread-place", place.unwrap_or_default().to_variant());
        // The commands on the style of the object: updating a style asks
        // for an object changed since it took it.
        let styles = info.as_ref().map(|i| &i.styles);
        let current = styles.and_then(|s| s.current);
        set(
            "object-style",
            current
                .map(crate::object_styles_pane::style_target)
                .unwrap_or_default()
                .to_variant(),
        );
        let has_styles = styles.is_some_and(|s| !s.styles.is_empty());
        let locked = info.as_ref().is_some_and(|i| i.object.locked);
        for (name, on) in [
            ("object-style", has_styles && !locked),
            (
                "update-object-style",
                styles.is_some_and(|s| s.modified) && !locked,
            ),
            ("new-object-style", has_styles && !locked),
            ("default-object-style", has_styles),
            ("apply-one-object-style", has_styles && !locked),
            ("apply-one-object-look", has_styles && !locked),
            ("redefine-one-object-style", has_styles && !locked),
            ("object-style-from-image", has_styles),
            ("rename-one-object-style", has_styles),
            (
                "delete-one-object-style",
                styles.is_some_and(|s| s.styles.len() > 1),
            ),
            ("rename-object-style", current.is_some()),
            (
                "delete-object-style",
                current.is_some() && styles.is_some_and(|s| s.styles.len() > 1),
            ),
        ] {
            // Through the rules: New Style from Selection also needs one
            // object (D-090).
            self.enable(name, on);
        }
    }

    /// Asks for an image, and makes an object style like `style` with its
    /// colors: Create Style from Image (B-300).
    fn object_style_from_image(self: &Rc<Self>, style: desk_model::StyleId) {
        let dialog = gtk::FileDialog::builder()
            .title(crate::i18n::tr("Choose an Image for the Style"))
            .modal(true)
            .filters(&crate::bullet_pictures::document_picture_filters(false))
            .build();
        let weak = Rc::downgrade(self);
        let window = self.window();
        dialog.open(Some(&window), gio::Cancellable::NONE, move |result| {
            if let (Some(this), Ok(file)) = (weak.upgrade(), result) {
                this.make_style_from_image(style, &file);
            }
        });
    }

    /// Makes an object style with the colors of the image of a file, or says
    /// that it cannot.
    fn make_style_from_image(&self, style: desk_model::StyleId, file: &gio::File) {
        use crate::i18n::tr;
        let Some(editor) = self.editor() else { return };
        let picture = crate::bullet_pictures::document_picture_from_file(file);
        if !picture.is_some_and(|picture| editor.new_style_from_image(style, &picture)) {
            let name = file.basename().unwrap_or_default();
            self.alert(
                &tr("Cannot open {name}").replace("{name}", &name.to_string_lossy()),
                &tr("The file is not an image, movie, sound or 3D object that Desk can read."),
            );
        }
    }

    /// Asks for a new name of an object style, and renames it; a name
    /// that another style of its kind has is refused, and an alert says
    /// so.
    fn rename_object_style(self: &Rc<Self>, editor: &TextEditor, id: desk_model::StyleId) {
        use adw::prelude::*;
        let document = editor.document();
        let Some(style) = document.object_styles().get(id) else {
            return;
        };
        let dialog = adw::AlertDialog::new(Some(&crate::i18n::tr("Rename Style")), None);
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let entry = adw::EntryRow::builder()
            .title(crate::i18n::tr("Name"))
            .activates_default(true)
            .build();
        entry.set_text(&crate::object_styles_pane::style_name(&style.name));
        list.append(&entry);
        dialog.set_extra_child(Some(&list));
        dialog.add_response("cancel", &crate::i18n::tr("_Cancel"));
        dialog.add_response("rename", &crate::i18n::tr("_Rename"));
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        let editor = editor.clone();
        dialog.connect_response(None, move |_, response| {
            let Some(this) = weak.upgrade() else { return };
            if response != "rename" {
                return;
            }
            if let Err(desk_model::ModelError::DuplicateStyleName(name)) =
                editor.rename_object_style(id, &entry.text())
            {
                let body = if name.is_empty() {
                    crate::i18n::tr("A style needs a name.")
                } else {
                    crate::i18n::tr("Another style is already named “{name}”.")
                        .replace("{name}", &name)
                };
                let error =
                    adw::AlertDialog::new(Some(&crate::i18n::tr("Rename Style")), Some(&body));
                error.add_response("close", &crate::i18n::tr("_Close"));
                error.present(Some(&this.window()));
            }
        });
        dialog.present(Some(&self.window()));
    }
}

impl DocumentWindow {
    /// The Fonts and Colors popovers, and the styles copied, pasted and
    /// imported.
    pub(super) fn add_style_actions(self: &Rc<Self>) {
        let fonts = gio::SimpleAction::new("fonts", None);
        let weak = Rc::downgrade(self);
        fonts.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = this.editor() else { return };
            let cell = this.editor.clone();
            let editor_of: crate::formatting::EditorOf = Rc::new(move || cell.borrow().clone());
            // The family of a selected shape's text (OBJ-13), in its Text
            // tab, or of selected text, in the Style tab of the Format pane
            // (step 2 of window M+): the pane shows first, so that the
            // popover has its row to open on.
            let object = editor.has_selected_objects();
            this.reveal_format(if object { "text" } else { "style" });
            let row = if object {
                this.inspector.object_font_row()
            } else {
                this.inspector.text_font_row()
            };
            let weak = Rc::downgrade(&this);
            when_shown(row, move |row| {
                let Some(this) = weak.upgrade() else { return };
                let Some(editor) = this.editor() else { return };
                let window = this.fonts.present(row, editor_of);
                let format = editor.format();
                window.show(&format.character, &format.paragraph);
            });
        });
        self.actions.add_action(&fonts);
        let colors = gio::SimpleAction::new("colors", None);
        let weak = Rc::downgrade(self);
        colors.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let object = this
                .editor()
                .is_some_and(|editor| editor.has_selected_objects());
            this.reveal_format(if object { "text" } else { "style" });
            when_shown(this.inspector.text_color_button(object), |button| {
                button.popup()
            });
        });
        self.actions.add_action(&colors);

        let copy_style = gio::SimpleAction::new("copy-style", None);
        let weak = Rc::downgrade(self);
        copy_style.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.copy_style();
                // Paste Style may now run in the other windows too.
                for window in WINDOWS.with(|w| w.borrow().clone()) {
                    window.refresh();
                }
            }
        });
        self.actions.add_action(&copy_style);
        let paste_style = gio::SimpleAction::new("paste-style", None);
        let weak = Rc::downgrade(self);
        paste_style.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.paste_style();
            }
        });
        self.actions.add_action(&paste_style);

        let import = gio::SimpleAction::new("import-styles", None);
        let weak = Rc::downgrade(self);
        import.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.import_styles();
            }
        });
        self.actions.add_action(&import);
    }

    /// Format > Phonetic Guide Text… and Remove Phonetic Guide Text of
    /// Pages 15.4: the reading over the selected text, or the word at the
    /// cursor, asked for in a dialog (W071).
    fn add_phonetic_guide_actions(self: &Rc<Self>) {
        let action = gio::SimpleAction::new("phonetic-guide", None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let Some(editor) = this.editor() else { return };
            let dialog = adw::AlertDialog::new(Some(&tr("Phonetic Guide Text")), None);
            let entry = gtk::Entry::builder()
                .text(editor.phonetic_guide().unwrap_or_default())
                .activates_default(true)
                .build();
            formatting::labelled(&entry, &tr("Reading"));
            dialog.set_extra_child(Some(&entry));
            dialog.add_response("cancel", &tr("_Cancel"));
            dialog.add_response("done", &tr("_Apply"));
            dialog.set_response_appearance("done", adw::ResponseAppearance::Suggested);
            dialog.set_default_response(Some("done"));
            dialog.set_close_response("cancel");
            let field = entry.clone();
            dialog.choose(
                Some(&this.window()),
                gio::Cancellable::NONE,
                move |response| {
                    if response == "done" {
                        editor.set_phonetic_guide(Some(&field.text()));
                    }
                },
            );
            entry.grab_focus();
        });
        self.actions.add_action(&action);
        let action = gio::SimpleAction::new("remove-phonetic-guide", None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                editor.set_phonetic_guide(None);
            }
        });
        self.actions.add_action(&action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_12_every_wrap_has_a_target() {
        for (name, _) in crate::format_pane::WRAPS {
            assert_eq!(wrap_of(name).map(wrap_name), Some(name));
        }
    }

    #[test]
    fn int_12_the_line_spacing_menu_names_multiples() {
        assert_eq!(spacing_name(LineSpacing::Multiple { percent: 150 }), "150");
        assert_eq!(
            spacing_name(LineSpacing::Exactly(desk_model::Length::from_points(18))),
            ""
        );
    }
}

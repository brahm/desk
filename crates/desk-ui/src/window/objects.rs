// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shapes, text boxes and connection lines of the Insert menu, and
//! the Arrange menu of Pages, for the selected objects (OBJ-04, OBJ-08,
//! OBJ-13, OBJ-24 to OBJ-26, OBJ-30 to OBJ-34, EST-21).

use crate::commands;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{ConnectionKind, Distribution, Layer, ObjectAlignment, PlaceholderKind};
use gtk::{gio, glib};

use super::DocumentWindow;
use crate::editing::{NewShape, PointChange, TextEditor};
use crate::i18n::{tr, trc};
use crate::shape_library;

/// The actions of these menus, which need a document.
pub(super) const OBJECT_ACTIONS: [&str; 69] = [
    "insert-equation",
    "insert-model",
    "reset-model-rotation",
    "play-model-animation",
    "record-audio",
    "insert-drawing",
    "edit-drawing",
    "finish-drawing",
    "play-drawing",
    "insert-library-shape",
    "save-to-my-shapes",
    "rename-my-shape",
    "delete-my-shape",
    "combine-shapes",
    "break-apart",
    "insert-image-gallery",
    "edit-equation",
    "mask-with-shape",
    "edit-mask",
    "unmask",
    "restore-colors",
    "duplicate-objects",
    "delete-objects",
    "replace-image",
    "replace-movie",
    "insert-picture",
    "move-to-master",
    "move-to-page",
    "background-selectable",
    "masters-selectable",
    "insert-connection",
    "insert-curved-connection",
    "insert-corner-connection",
    "change-line-type",
    "draw-with-pen",
    "make-editable",
    "make-sharp-point",
    "make-smooth-point",
    "make-bezier-point",
    "delete-points",
    "join-points",
    "split-path",
    "close-path",
    "finish-mode",
    "smooth-path",
    "sharpen-path",
    "insert-shape",
    "insert-text-box",
    "add-linked-text-box",
    "start-thread",
    "new-thread",
    "select-thread",
    "remove-from-thread",
    "bring-to-front",
    "bring-forward",
    "send-backward",
    "send-to-back",
    "align-objects",
    "distribute-objects",
    "group",
    "ungroup",
    "define-text-placeholder",
    "define-media-placeholder",
    "lock",
    "unlock",
    "flip-horizontal",
    "flip-vertical",
    "reapply-defaults",
    "reset-text-handles",
];

/// What an action does to the editor.
type EditorAction = fn(&TextEditor);
/// What an action with a choice does to the editor.
type ChoiceAction = fn(&TextEditor, &str);

impl DocumentWindow {
    pub(super) fn add_object_actions(self: &Rc<Self>) {
        let simple: [(&str, EditorAction); 53] = [
            // Insert > Drawing of Pages 15.4, and Edit Drawing, Done and
            // Play of the Drawing tab (W117).
            ("insert-drawing", TextEditor::start_drawing),
            ("reset-model-rotation", TextEditor::reset_model_rotation),
            // Play and Pause of the animation of a 3D object (W116).
            ("play-model-animation", TextEditor::play_model_animation),
            ("edit-drawing", |e| {
                e.edit_drawing();
            }),
            ("finish-drawing", TextEditor::finish_drawing),
            ("play-drawing", |e| {
                if e.drawing_playing() {
                    e.stop_drawing_animation();
                } else {
                    e.play_drawing();
                }
            }),
            // The editor of equations, for a new one or the selected one
            // (W104).
            ("insert-equation", TextEditor::insert_equation_dialog),
            ("edit-equation", TextEditor::edit_equation_dialog),
            // Insert > Image Gallery of Pages 15.4 (W111).
            ("insert-image-gallery", TextEditor::insert_gallery),
            // Format > Shapes and Lines > Break Apart of Pages 15.4 (W113).
            ("break-apart", TextEditor::break_apart_shapes),
            ("edit-mask", |e| {
                e.edit_mask();
            }),
            ("unmask", TextEditor::unmask_picture),
            ("restore-colors", TextEditor::restore_colors),
            ("duplicate-objects", TextEditor::duplicate_objects),
            // Delete of the context menu of objects, as the Delete key.
            ("delete-objects", TextEditor::delete_objects),
            ("move-to-master", TextEditor::move_objects_to_master),
            ("move-to-page", TextEditor::move_objects_to_page),
            ("insert-text-box", |e| e.insert_shape(NewShape::TextBox)),
            ("insert-connection", |e| {
                e.insert_connection(ConnectionKind::Straight);
            }),
            ("insert-curved-connection", |e| {
                e.insert_connection(ConnectionKind::Curved);
            }),
            ("insert-corner-connection", |e| {
                e.insert_connection(ConnectionKind::Corner { down: false });
            }),
            ("change-line-type", TextEditor::change_line_type),
            ("draw-with-pen", TextEditor::start_pen),
            ("make-editable", |e| {
                e.make_editable();
            }),
            // The menu of a point of a shape, and Done of its bar (W114).
            ("make-sharp-point", |e| e.change_points(PointChange::Sharp)),
            ("make-smooth-point", |e| {
                e.change_points(PointChange::Smooth);
            }),
            ("make-bezier-point", |e| {
                e.change_points(PointChange::Bezier);
            }),
            ("delete-points", |e| e.change_points(PointChange::Delete)),
            ("join-points", |e| e.change_points(PointChange::Join)),
            ("split-path", |e| e.change_points(PointChange::Split)),
            ("close-path", |e| e.change_points(PointChange::Close)),
            ("finish-mode", TextEditor::finish_mode),
            ("smooth-path", |e| e.reshape_path(false)),
            ("sharpen-path", |e| e.reshape_path(true)),
            ("add-linked-text-box", TextEditor::add_linked_text_box),
            ("start-thread", TextEditor::start_thread),
            ("new-thread", TextEditor::new_thread),
            ("select-thread", TextEditor::select_thread),
            ("remove-from-thread", TextEditor::remove_from_thread),
            ("bring-to-front", |e| e.layer_objects(Layer::Front)),
            ("bring-forward", |e| e.layer_objects(Layer::Forward)),
            ("send-backward", |e| e.layer_objects(Layer::Backward)),
            ("send-to-back", |e| e.layer_objects(Layer::Back)),
            ("group", TextEditor::group_objects),
            ("ungroup", TextEditor::ungroup_objects),
            ("define-text-placeholder", |e| {
                e.toggle_placeholder(PlaceholderKind::Text);
            }),
            ("define-media-placeholder", |e| {
                e.toggle_placeholder(PlaceholderKind::Media);
            }),
            ("lock", |e| e.lock_objects(true)),
            ("unlock", |e| e.lock_objects(false)),
            ("flip-horizontal", |e| e.flip_objects(true)),
            ("flip-vertical", |e| e.flip_objects(false)),
            ("reapply-defaults", TextEditor::reapply_defaults),
            ("reset-text-handles", TextEditor::reset_text_and_handles),
        ];
        for (name, run) in simple {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                // Pages selected in the thumbnails take Duplicate.
                if name == "duplicate-objects" && this.thumbnails.take_shortcut("duplicate") {
                    return;
                }
                if let Some(editor) = this.editor() {
                    run(&editor);
                }
                // As Pages does, when the tabs of the box are in sight
                // (PS-3247).
                if name == "start-thread" && this.inspector.shows_format() {
                    this.inspector.show_tab("style");
                }
            });
            self.actions.add_action(&action);
        }
        // Replace Image… and Replace Movie… of the context menu: another
        // file in its place, as Replace of the tab of the object (B-248).
        for (name, replaced) in [
            ("replace-image", crate::replace_file::Replaced::Picture),
            ("replace-movie", crate::replace_file::Replaced::Media),
        ] {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                let weak = Rc::downgrade(&this);
                crate::replace_file::choose(
                    &this.window(),
                    Rc::new(move || weak.upgrade().and_then(|this| this.editor())),
                    replaced,
                );
            });
            self.actions.add_action(&action);
        }
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("insert-picture", None);
        action.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.choose_picture();
            }
        });
        self.actions.add_action(&action);
        // Insert > 3D Object (W116).
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("insert-model", None);
        action.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.choose_model();
            }
        });
        self.actions.add_action(&action);
        // Insert > Record Audio of Pages 15.4 (W118).
        let weak = Rc::downgrade(self);
        let action = gio::SimpleAction::new("record-audio", None);
        action.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let editor = Rc::downgrade(&this);
            crate::record_dialog::open(&this.window(), crate::recorder::MICROPHONE, move |media| {
                if let Some(editor) = editor.upgrade().and_then(|this| this.editor()) {
                    editor.insert_media(media, None);
                }
            });
        });
        self.actions.add_action(&action);
        self.add_media_browser_action();
        self.add_selectable_actions();
        self.add_my_shapes_actions();
        let with_string: [(&str, ChoiceAction); 5] = [
            // Unite, Intersect, Subtract and Exclude of Pages 15.4 (W113).
            ("combine-shapes", |e, value| {
                e.combine_shapes(match value {
                    "intersect" => desk_model::Combine::Intersect,
                    "subtract" => desk_model::Combine::Subtract,
                    "exclude" => desk_model::Combine::Exclude,
                    _ => desk_model::Combine::Unite,
                })
            }),
            ("insert-shape", |e, value| {
                e.insert_shape(named_shape(value))
            }),
            ("mask-with-shape", |e, value| {
                e.mask_picture(named_shape(value))
            }),
            ("align-objects", |e, value| {
                let alignment = match value {
                    "center" => ObjectAlignment::Center,
                    "right" => ObjectAlignment::Right,
                    "top" => ObjectAlignment::Top,
                    "middle" => ObjectAlignment::Middle,
                    "bottom" => ObjectAlignment::Bottom,
                    _ => ObjectAlignment::Left,
                };
                e.align_objects(alignment);
            }),
            ("distribute-objects", |e, value| {
                e.distribute_objects(match value {
                    "vertically" => Distribution::Vertically,
                    "evenly" => Distribution::Evenly,
                    _ => Distribution::Horizontally,
                });
            }),
        ];
        for (name, run) in with_string {
            let weak = Rc::downgrade(self);
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(move |_, parameter| {
                let Some(value) = parameter.and_then(|p| p.get::<String>()) else {
                    return;
                };
                if let Some(editor) = weak.upgrade().and_then(|this| this.editor()) {
                    run(&editor, &value);
                }
            });
            self.actions.add_action(&action);
        }
    }

    /// Asks for a 3D model to put on the page (W116).
    fn choose_model(self: &Rc<Self>) {
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&crate::bullet_pictures::model_filter());
        let dialog = gtk::FileDialog::builder()
            .title(tr("Choose a 3D Object"))
            .modal(true)
            .filters(&filters)
            .build();
        let weak = Rc::downgrade(self);
        dialog.open(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |result| {
                let (Some(this), Ok(file)) = (weak.upgrade(), result) else {
                    return;
                };
                let Some(editor) = this.editor() else { return };
                match crate::bullet_pictures::model_from_file(&file) {
                    Some(model) => editor.insert_model(model, None),
                    None => this.alert(
                        &tr("Cannot open {name}").replace(
                            "{name}",
                            &file
                                .basename()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        ),
                        &tr("The file is not a 3D object that Desk can read."),
                    ),
                }
            },
        );
    }

    /// Asks for an image, a PDF, a movie or a sound, and puts it on the
    /// page (OBJ-01, OBJ-18).
    fn choose_picture(self: &Rc<Self>) {
        let filters = crate::bullet_pictures::document_picture_filters(true);
        let dialog = gtk::FileDialog::builder()
            .title(tr("Choose an Image, Movie, Sound or 3D Object"))
            .modal(true)
            .filters(&filters)
            .build();
        let weak = Rc::downgrade(self);
        dialog.open(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |result| {
                let (Some(this), Ok(file)) = (weak.upgrade(), result) else {
                    return;
                };
                let Some(editor) = this.editor() else { return };
                if !editor.insert_file(&file, None) {
                    this.alert(
                        &tr("Cannot open {name}").replace(
                            "{name}",
                            &file
                                .basename()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        ),
                        &tr("The file is not an image, movie, sound or 3D object that Desk can read."),
                    );
                }
            },
        );
    }
}

impl DocumentWindow {
    /// The shapes of the library and of My Shapes, Save to My Shapes of
    /// Format > Shapes and Lines of Pages, and Rename and Delete of the
    /// shapes of My Shapes (W113).
    fn add_my_shapes_actions(self: &Rc<Self>) {
        let action = gio::SimpleAction::new("insert-library-shape", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, parameter| {
            let (Some(this), Some(value)) = (weak.upgrade(), parameter.and_then(|p| p.str()))
            else {
                return;
            };
            this.shape_library.popover().popdown();
            let made = match value.strip_prefix("mine:") {
                Some(id) => u64::from_str_radix(id, 16).ok().and_then(|id| {
                    shape_library::read_saved(&shape_library::saved_path())
                        .into_iter()
                        .find(|s| s.id == id)?
                        .made()
                }),
                None => shape_library::entry(value).and_then(shape_library::Entry::made),
            };
            if let (Some(editor), Some(made)) = (this.editor(), made) {
                editor.insert_library_shape(made);
                shape_library::add_used(&shape_library::used_path(), value);
            }
        });
        self.actions.add_action(&action);
        let action = gio::SimpleAction::new("save-to-my-shapes", None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let shapes = this.editor().map_or(Vec::new(), |e| e.shapes_to_save());
            // They are saved at once. The dialog names one alone: Cancel
            // leaves the name it has, as in Pages. Several are renamed in
            // the library.
            let file = shape_library::saved_path();
            let why = match shape_library::add_saved(&file, &tr("Shape"), &shapes) {
                Ok(saved) => {
                    let [saved] = &saved[..] else {
                        this.shape_library.open_on_mine();
                        return;
                    };
                    let target = Rc::downgrade(&this);
                    this.ask_shape_name(saved, move || {
                        if let Some(this) = target.upgrade() {
                            this.shape_library.open_on_mine();
                        }
                    });
                    return;
                }
                Err(shape_library::SaveError::Unsupported) => {
                    tr("This shape cannot be saved to My Shapes.")
                }
                Err(shape_library::SaveError::Full) => {
                    tr("My Shapes is full. Delete a shape of it to save another.")
                }
                Err(shape_library::SaveError::File(error)) => {
                    glib::g_warning!("desk", "cannot save to My Shapes: {error}");
                    tr("The file of My Shapes cannot be read or written.")
                }
            };
            this.alert(&tr("Cannot Save the Shape"), &why);
        });
        self.actions.add_action(&action);
        let action = gio::SimpleAction::new("rename-my-shape", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, parameter| {
            let (Some(this), Some(id)) = (weak.upgrade(), saved_id(parameter)) else {
                return;
            };
            let file = shape_library::saved_path();
            let Some(shape) = shape_library::read_saved(&file)
                .into_iter()
                .find(|s| s.id == id)
            else {
                return;
            };
            let target = Rc::downgrade(&this);
            this.shape_library.popover().popdown();
            this.ask_shape_name(&shape, move || {
                if let Some(this) = target.upgrade() {
                    this.shape_library.open_on_mine();
                }
            });
        });
        self.actions.add_action(&action);
        let action = gio::SimpleAction::new("delete-my-shape", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, parameter| {
            let (Some(this), Some(id)) = (weak.upgrade(), saved_id(parameter)) else {
                return;
            };
            let file = shape_library::saved_path();
            let Some(shape) = shape_library::read_saved(&file)
                .into_iter()
                .find(|s| s.id == id)
            else {
                return;
            };
            this.shape_library.popover().popdown();
            let dialog = adw::AlertDialog::new(
                Some(&tr("Delete “{name}”?").replace("{name}", &shape.name)),
                Some(&tr(
                    "The shape is deleted from My Shapes. This cannot be undone.",
                )),
            );
            dialog.add_response("cancel", &tr("_Cancel"));
            dialog.add_response("delete", &tr("_Delete"));
            dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            let target = Rc::downgrade(&this);
            dialog.choose(
                Some(&this.window()),
                gio::Cancellable::NONE,
                move |response| {
                    let Some(this) = target.upgrade() else { return };
                    if response == "delete" {
                        shape_library::delete_saved(&file, id);
                    }
                    this.shape_library.open_on_mine();
                },
            );
        });
        self.actions.add_action(&action);
    }

    /// Renames a shape of My Shapes in a dialog, and then goes on whether
    /// it was renamed or not.
    fn ask_shape_name(self: &Rc<Self>, shape: &shape_library::Saved, then: impl Fn() + 'static) {
        let dialog = adw::AlertDialog::new(Some(&tr("Rename Shape")), None);
        let entry = gtk::Entry::builder()
            .text(&shape.name)
            .activates_default(true)
            .build();
        crate::formatting::labelled(&entry, &tr("Name"));
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", &tr("_Cancel"));
        dialog.add_response("done", &tr("_Rename"));
        dialog.set_response_appearance("done", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("done"));
        dialog.set_close_response("cancel");
        let (field, id) = (entry.clone(), shape.id);
        dialog.choose(
            Some(&self.window()),
            gio::Cancellable::NONE,
            move |response| {
                if response == "done" {
                    shape_library::rename_saved(&shape_library::saved_path(), id, &field.text());
                }
                then();
            },
        );
        entry.grab_focus();
        entry.select_region(0, -1);
    }
}

/// The id of a shape of My Shapes that an action names.
fn saved_id(parameter: Option<&glib::Variant>) -> Option<u64> {
    let value = parameter?.get::<String>()?;
    u64::from_str_radix(&value, 16).ok()
}

impl DocumentWindow {
    /// Makes the objects behind the text, or those of the masters,
    /// selectable or not (OBJ-25, EST-21).
    fn add_selectable_actions(self: &Rc<Self>) {
        for (name, masters) in [
            ("background-selectable", false),
            ("masters-selectable", true),
        ] {
            let action = gio::SimpleAction::new_stateful(name, None, &false.to_variant());
            let weak = Rc::downgrade(self);
            action.connect_change_state(move |action, value| {
                let (Some(editor), Some(on)) = (
                    weak.upgrade().and_then(|this| this.editor()),
                    value.and_then(|v| v.get::<bool>()),
                ) else {
                    return;
                };
                let mut selectable = editor.selectable();
                if masters {
                    selectable.masters = on;
                } else {
                    selectable.background = on;
                }
                editor.set_selectable(selectable);
                action.set_state(&on.to_variant());
            });
            self.actions.add_action(&action);
        }
    }

    /// Opens the popover of Media, with the Media Browser, whose items go
    /// on the page shown (INT-14).
    fn add_media_browser_action(self: &Rc<Self>) {
        let action = gio::SimpleAction::new("media-browser", None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.media_button.popup();
            }
        });
        self.actions.add_action(&action);
    }

    /// The Media Browser, made the first time it is asked for.
    pub(super) fn media_browser(self: &Rc<Self>) -> Rc<crate::media_browser::MediaBrowser> {
        self.media_browser
            .get_or_init(|| {
                let weak = Rc::downgrade(self);
                crate::media_browser::MediaBrowser::new(move |file| {
                    let Some(this) = weak.upgrade() else { return };
                    this.media_button.popdown();
                    if let Some(editor) = this.editor() {
                        editor.insert_file(file, None);
                    }
                    // The keys are for what was put there. The list that
                    // closed takes the focus at the end of the double
                    // click, so this comes after it.
                    let view = this.view.clone();
                    glib::idle_add_local_once(move || {
                        view.area().grab_focus();
                    });
                })
            })
            .clone()
    }
}

/// The shapes of Insert Shape and Mask with Shape, with their values.
pub(super) fn shape_names() -> [(String, &'static str); 12] {
    [
        (tr("_Rectangle"), "rectangle"),
        (tr("Rounded Re_ctangle"), "rounded"),
        (tr("_Oval"), "ellipse"),
        (tr("Tr_iangle"), "triangle"),
        (tr("Ri_ght Triangle"), "right-triangle"),
        (tr("_Diamond"), "diamond"),
        (tr("_Arrow"), "arrow"),
        (tr("Dou_ble Arrow"), "double-arrow"),
        (tr("_Star"), "star"),
        (tr("_Polygon"), "polygon"),
        (tr("_Quote Bubble"), "quote-bubble"),
        (tr("Call_out"), "callout"),
    ]
}

/// The shape that a value of Insert Shape and Mask with Shape names.
fn named_shape(value: &str) -> NewShape {
    match value {
        "rounded" => NewShape::RoundedRectangle,
        "ellipse" => NewShape::Ellipse,
        "triangle" => NewShape::Triangle,
        "right-triangle" => NewShape::RightTriangle,
        "diamond" => NewShape::Diamond,
        "arrow" => NewShape::Arrow,
        "double-arrow" => NewShape::DoubleArrow,
        "star" => NewShape::Star,
        "polygon" => NewShape::Polygon,
        "quote-bubble" => NewShape::QuoteBubble,
        "callout" => NewShape::Callout,
        "line" => NewShape::Line,
        "arrow-line" => NewShape::ArrowLine { both: false },
        "double-arrow-line" => NewShape::ArrowLine { both: true },
        _ => NewShape::Rectangle,
    }
}

/// Align Objects and Distribute Objects, of Arrange and of the context
/// menu of objects.
pub(crate) fn placing_menu() -> gio::Menu {
    let align = gio::Menu::new();
    for (label, value) in [
        (tr("_Left"), "left"),
        (tr("_Center"), "center"),
        (tr("_Right"), "right"),
        (tr("_Top"), "top"),
        (tr("_Middle"), "middle"),
        (tr("_Bottom"), "bottom"),
    ] {
        align.append(Some(&label), Some(&format!("win.align-objects('{value}')")));
    }
    let distribute = gio::Menu::new();
    distribute.append_item(&commands::item("win.distribute-objects('horizontally')"));
    distribute.append_item(&commands::item("win.distribute-objects('vertically')"));
    distribute.append_item(&commands::item("win.distribute-objects('evenly')"));
    let placing = gio::Menu::new();
    placing.append_submenu(Some(&commands::label("win.align-objects")), &align);
    placing.append_submenu(Some(&tr("_Distribute Objects")), &distribute);
    placing
}

/// The shapes of Mask with Shape (OBJ-04).
pub(crate) fn mask_menu() -> gio::Menu {
    let masks = gio::Menu::new();
    for (label, value) in shape_names() {
        masks.append(
            Some(&label),
            Some(&format!("win.mask-with-shape('{value}')")),
        );
    }
    masks
}

/// The Arrange menu of Pages (OBJ-04, OBJ-24, OBJ-26, OBJ-30, OBJ-32,
/// OBJ-34).
pub(crate) fn arrange_menu() -> gio::Menu {
    let layers = gio::Menu::new();
    layers.append_item(&commands::item("win.bring-to-front"));
    layers.append_item(&commands::item("win.bring-forward"));
    layers.append_item(&commands::item("win.send-backward"));
    layers.append_item(&commands::item("win.send-to-back"));
    let placing = placing_menu();
    placing.append_item(&commands::item("win.flip-horizontal"));
    placing.append_item(&commands::item("win.flip-vertical"));
    let shape = gio::Menu::new();
    shape.append_item(&commands::item("win.make-editable"));
    // Format > Shapes and Lines of Pages 16.0 (W114).
    for kind in ["sharp", "smooth", "bezier"] {
        shape.append_item(&commands::item(&format!("win.make-{kind}-point")));
    }
    shape.append_item(&commands::item("win.smooth-path"));
    shape.append_item(&commands::item("win.sharpen-path"));
    shape.append_item(&commands::item("win.reset-text-handles"));
    // The mask of the selected picture (OBJ-04).
    shape.append_submenu(Some(&commands::label("win.mask-with-shape")), &mask_menu());
    shape.append_item(&commands::item("win.edit-mask"));
    shape.append_item(&commands::item("win.unmask"));
    // Format > Shapes and Lines of Pages 15.4 (W113).
    let combine = gio::Menu::new();
    // Without mnemonics: every letter of them is taken in the menu.
    for value in ["unite", "intersect", "subtract", "exclude"] {
        combine.append_item(&commands::item(&format!("win.combine-shapes('{value}')")));
    }
    combine.append_item(&commands::item("win.break-apart"));
    combine.append_item(&commands::item("win.save-to-my-shapes"));
    shape.append_section(None, &combine);
    let grouping = gio::Menu::new();
    // A copy a little lower and to the right (OBJ-22).
    grouping.append_item(&commands::item_as(
        "win.duplicate-objects",
        &trc("Arrange", "Dupl_icate"),
    ));
    grouping.append_item(&commands::item("win.group"));
    grouping.append_item(&commands::item("win.ungroup"));
    grouping.append_item(&commands::item("win.lock"));
    grouping.append_item(&commands::item("win.unlock"));
    // The masters of the sections and the background (EST-21, OBJ-25).
    let masters = gio::Menu::new();
    masters.append_item(&commands::item("win.move-to-master"));
    masters.append_item(&commands::item("win.move-to-page"));
    masters.append_item(&commands::item("win.background-selectable"));
    masters.append_item(&commands::item("win.masters-selectable"));
    let menu = gio::Menu::new();
    menu.append_section(None, &layers);
    menu.append_section(None, &placing);
    menu.append_section(None, &grouping);
    menu.append_section(None, &shape);
    menu.append_section(None, &masters);
    menu
}

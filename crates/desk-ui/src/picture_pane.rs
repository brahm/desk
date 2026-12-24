// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The image tools of Pages, for a selected picture: its mask (OBJ-04),
//! Instant Alpha (OBJ-06), the adjustments of Pages 15.4 with Enhance
//! and Adjust Image behind them (OBJ-07, W110) and Reduce File Size
//! (OBJ-05).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use adw::prelude::*;
use desk_model::{Frame, ObjectKind};

use crate::editing::{NewShape, ObjectInfo, TextEditor};
use crate::formatting::EditorOf;
use crate::i18n::tr;
use crate::rows::{self, SliderRow};
use crate::{adjust_dialog, replace_file};

/// The shapes of Mask with Shape, in the order of their list (OBJ-04).
const MASK_SHAPES: [NewShape; 12] = [
    NewShape::Rectangle,
    NewShape::RoundedRectangle,
    NewShape::Ellipse,
    NewShape::Triangle,
    NewShape::RightTriangle,
    NewShape::Diamond,
    NewShape::Arrow,
    NewShape::DoubleArrow,
    NewShape::Star,
    NewShape::Polygon,
    NewShape::QuoteBubble,
    NewShape::Callout,
];

/// A mask that shows all of a picture in its frame.
pub(crate) fn whole_mask(frame: Frame) -> Frame {
    Frame {
        x: desk_model::Length::ZERO,
        y: desk_model::Length::ZERO,
        width: frame.width,
        height: frame.height,
    }
}

/// The groups of the Image tab of the Inspector, as the mockup
/// `format-image-image` draws them.
pub struct PictureGroup {
    groups: [adw::PreferencesGroup; 5],
    /// The name of the file, and Replace.
    file: adw::ActionRow,
    /// The shape of the mask: Mask with Shape (OBJ-04).
    mask_shape: adw::ComboRow,
    /// Exposure and Saturation, as the Image tab of Pages 15.4 shows
    /// them (W110).
    exposure: Rc<SliderRow>,
    saturation: Rc<SliderRow>,
    /// Enhance, with a check mark while it is on.
    enhance: adw::ButtonRow,
    /// Takes the adjustments off, once there is one.
    reset: adw::ButtonRow,
    /// What the window Adjust Image shows, while it is open.
    window: RefCell<Weak<adjust_dialog::Content>>,
    /// What the picture shows, for those who cannot see it (W163).
    description: adw::EntryRow,
    updating: Cell<bool>,
}

impl PictureGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let group = |title: String, rows: &[&gtk::Widget]| {
            let group = adw::PreferencesGroup::builder().title(title).build();
            for row in rows {
                group.add(*row);
            }
            group
        };
        let edit = rows::command(&tr("Edit Mask"), &tr("Edit"));
        edit.set_subtitle(&tr("Shows only a part of the picture"));
        edit.set_action_name(Some("win.edit-mask"));
        let names = [
            tr("Rectangle"),
            tr("Rounded Rectangle"),
            tr("Oval"),
            tr("Triangle"),
            tr("Right Triangle"),
            tr("Diamond"),
            tr("Arrow"),
            tr("Double Arrow"),
            tr("Star"),
            tr("Polygon"),
            tr("Quote Bubble"),
            tr("Callout"),
            // A shape of another program, which none of these is.
            tr("Other Shape"),
        ];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mask_shape = adw::ComboRow::builder()
            .title(tr("Mask Shape"))
            .model(&gtk::StringList::new(&names))
            .build();
        let alpha = rows::command(&tr("Instant Alpha"), &tr("Take Out a Color"));
        alpha.set_action_name(Some("win.instant-alpha"));
        let exposure = adjust_dialog::EXPOSURE.row(editor.clone());
        let saturation = adjust_dialog::SATURATION.row(editor.clone());
        let enhance = adjust_dialog::button(&tr("Enhance"), &editor, adjust_dialog::enhance);
        let more = adw::ButtonRow::builder().title(tr("Adjust Image…")).build();
        let reset = adjust_dialog::button(&tr("Reset Image"), &editor, adjust_dialog::reset);
        // As the Image tab of Pages 15.4 has it, under the picture.
        let description = adw::EntryRow::builder()
            .title(tr("Description"))
            .tooltip_text(tr(
                "Says what the picture shows, for those who cannot see it",
            ))
            .build();
        let reduce = rows::command(&tr("Reduce File Size"), &tr("Reduce"));
        reduce.set_subtitle(&tr("Removes what the mask hides"));
        reduce.set_tooltip_text(Some(&tr(
            "Keeps only the part of the picture that shows, at the size it is shown",
        )));
        let file = replace_file::row(editor.clone(), replace_file::Replaced::Picture);
        let this = Rc::new(Self {
            groups: [
                group(tr("Image"), &[file.upcast_ref()]),
                group(
                    tr("Mask and Transparency"),
                    &[
                        edit.upcast_ref(),
                        mask_shape.upcast_ref(),
                        alpha.upcast_ref(),
                    ],
                ),
                group(
                    tr("Adjustments"),
                    &[
                        exposure.row().upcast_ref(),
                        saturation.row().upcast_ref(),
                        enhance.upcast_ref(),
                        more.upcast_ref(),
                        reset.upcast_ref(),
                    ],
                ),
                group(tr("Description"), &[description.upcast_ref()]),
                group(tr("File Size"), &[reduce.upcast_ref()]),
            ],
            file,
            mask_shape,
            exposure,
            saturation,
            enhance,
            reset,
            window: RefCell::default(),
            description,
            updating: Cell::new(false),
        });

        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        rows::connect_text(&this.description, move |text| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let Some(editor) = of() else { return };
            let text = text.trim();
            let new = (!text.is_empty()).then(|| Arc::<str>::from(text));
            // Only a picture takes the description of this row: the
            // selection may have moved on before the row lost the focus.
            let old = editor
                .object_info()
                .filter(|i| matches!(i.object.kind, ObjectKind::Image(_)))
                .map(|i| i.object.picture.description);
            if old.is_some_and(|old| old != new) {
                editor.set_object("Description", move |object| {
                    object.picture.description = new;
                });
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        this.mask_shape.connect_selected_notify(move |row| {
            let Some(this) = weak.upgrade() else { return };
            if this.updating.get() {
                return;
            }
            let chosen = MASK_SHAPES.get(row.selected() as usize);
            if let (Some(chosen), Some(editor)) = (chosen, of()) {
                editor.mask_picture(*chosen);
            }
        });
        let weak = Rc::downgrade(&this);
        let of = editor.clone();
        more.connect_activated(move |row| {
            if let Some(this) = weak.upgrade() {
                this.window.replace(adjust_dialog::open(row, &of));
            }
        });
        reduce.connect_activated(move |_| {
            if let Some(editor) = editor() {
                reduce_picture(&editor);
            }
        });
        this
    }

    /// The groups, to put in the Inspector.
    pub fn groups(&self) -> Vec<gtk::Widget> {
        self.groups.iter().map(|g| g.clone().upcast()).collect()
    }

    /// Shows the selected picture, or hides the groups when no picture is
    /// selected.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let shown = info.and_then(|info| match &info.object.kind {
            ObjectKind::Image(picture) => Some((info, picture)),
            _ => None,
        });
        for group in &self.groups {
            group.set_visible(shown.is_some());
        }
        let Some((info, picture)) = shown else { return };
        let editable = info.count == 1 && !info.object.locked;
        for group in &self.groups {
            group.set_sensitive(editable);
        }
        self.updating.set(true);
        let name = picture.name.as_deref();
        self.file
            .set_subtitle(&replace_file::said(name, picture.format().extension()));
        self.file.set_tooltip_text(name);
        let settings = &info.object.picture;
        let description = settings.description.as_deref().unwrap_or_default();
        if self.description.text() != description {
            self.description.set_text(description);
        }
        let shape = settings
            .mask_shape
            .clone()
            .unwrap_or(desk_model::Shape::Rectangle);
        let index = MASK_SHAPES
            .iter()
            .position(|s| s.shape().as_ref() == Some(&shape))
            .unwrap_or(MASK_SHAPES.len());
        if self.mask_shape.selected() != index as u32 {
            self.mask_shape.set_selected(index as u32);
        }
        let adjust = &settings.adjust;
        adjust_dialog::EXPOSURE.show(&self.exposure, adjust);
        adjust_dialog::SATURATION.show(&self.saturation, adjust);
        adjust_dialog::show_enhanced(&self.enhance, adjust);
        self.reset.set_sensitive(!adjust.is_none());
        self.updating.set(false);
        let window = self.window.borrow().upgrade();
        if let Some(window) = window {
            window.show(adjust);
        }
    }
}

/// Reduce File Size of the selected picture: keeps the part that shows, at
/// the size it is shown (OBJ-05).
fn reduce_picture(editor: &TextEditor) {
    editor.set_object("Reduce File Size", |object| {
        let ObjectKind::Image(picture) = &object.kind else {
            return;
        };
        let size = (object.frame.width.to_pt(), object.frame.height.to_pt());
        if let Some(reduced) = desk_render::reduced_picture(picture, object.picture.mask, size) {
            object.kind = ObjectKind::Image(reduced);
            // What shows is all of the picture now, still in the shape of
            // its mask.
            object.picture.mask = object
                .picture
                .mask_shape
                .is_some()
                .then(|| whole_mask(object.frame));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::DocumentView;
    use desk_model::Document;

    /// A PNG file of `side` pixels in noisy colors, in a folder of its own.
    fn picture_file(name: &str, side: i32) -> std::path::PathBuf {
        let mut surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, side, side).unwrap();
        let mut noise = 1u32;
        for byte in surface.data().unwrap().iter_mut() {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            *byte = noise as u8;
        }
        let folder = std::env::temp_dir().join(format!("desk-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        surface
            .write_to_png(&mut std::fs::File::create(&path).unwrap())
            .unwrap();
        path
    }

    #[test]
    fn b124_images_ac21_the_file_row_names_the_file() {
        crate::with_gtk(|| {
            let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
            let of = editor.clone();
            let pane = PictureGroup::new(Rc::new(move || Some(of.clone())));
            let said = || {
                pane.show(editor.object_info().as_ref());
                pane.file.subtitle().unwrap().to_string()
            };
            let path = picture_file("sun & sea.png", 200);
            let file = gtk::gio::File::for_path(&path);
            assert!(editor.insert_file(&file, Some((0, 100.0, 100.0))));
            assert_eq!(said(), "sun &amp; sea.png");
            assert_eq!(pane.file.tooltip_text().as_deref(), Some("sun & sea.png"));
            // Fewer pixels, from the same file.
            editor.set_object("Size", |object| {
                object.frame.width = desk_model::Length::from_pt(20.0);
                object.frame.height = desk_model::Length::from_pt(20.0);
            });
            reduce_picture(&editor);
            let info = editor.object_info().unwrap();
            let ObjectKind::Image(reduced) = &info.object.kind else {
                panic!("an image");
            };
            assert_eq!(
                (reduced.width(), said().as_str()),
                (40, "sun &amp; sea.png")
            );
            // Another file, and one that came from none.
            let other = picture_file("moon.png", 30);
            let mut picture = crate::bullet_pictures::document_picture_from_file(
                &gtk::gio::File::for_path(other),
            )
            .unwrap();
            editor.replace_picture(picture.clone());
            assert_eq!(said(), "moon.png");
            editor.undo();
            assert_eq!(said(), "sun &amp; sea.png");
            picture.name = None;
            editor.replace_picture(picture);
            assert_eq!(said(), "PNG");
            assert_eq!(pane.file.tooltip_text(), None);
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        });
    }
}

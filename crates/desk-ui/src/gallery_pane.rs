// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Gallery tab of the Inspector, for a selected image gallery (W111,
//! PXV-23), as the mockup `format-gallery-gallery` draws it: its title and
//! caption, the list of its images, and the description of the one shown.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use adw::prelude::*;
use desk_model::{Gallery, NodeId, ObjectKind, Picture};
use gtk::{gdk, glib};

use crate::bullet_pictures;
use crate::editing::ObjectInfo;
use crate::formatting::{EditorOf, labelled};
use crate::i18n::{tr, trn};
use crate::rows;

/// The size of the pictures of the list, in pixels.
const THUMBNAIL: (i32, i32) = (44, 32);

/// What a dragged image says before its number.
const DRAGGED: &str = "desk-gallery-image:";

/// A row of the list, and the image that it shows.
struct ImageRow {
    row: adw::ActionRow,
    thumbnail: gtk::Image,
    /// Says that the page shows the image.
    shown: gtk::Label,
    picture: RefCell<Option<Picture>>,
}

/// The groups of the Gallery tab.
pub struct GalleryGroup {
    groups: [adw::PreferencesGroup; 3],
    title: adw::SwitchRow,
    caption: adw::SwitchRow,
    /// A caption for each image, or one for all of them.
    caption_text: adw::ComboRow,
    /// The rows of the images, where several can be chosen, and `count`.
    list: gtk::ListBox,
    images: RefCell<Vec<ImageRow>>,
    /// The gallery that the list shows, and which of its images it said was
    /// shown.
    listed: Cell<Option<(NodeId, usize)>>,
    /// How many images there are, with + and −.
    count: adw::ActionRow,
    remove: gtk::Button,
    description: adw::EntryRow,
    /// The gallery and the image that the description is of.
    described: Cell<Option<(NodeId, usize)>>,
    editor: EditorOf,
    updating: Cell<bool>,
}

impl GalleryGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let title = adw::SwitchRow::builder().title(tr("Title")).build();
        let caption = adw::SwitchRow::builder().title(tr("Caption")).build();
        let kinds = [tr("One for Each Image"), tr("Same for All Images")];
        let caption_text = adw::ComboRow::builder()
            .title(tr("Caption Text"))
            .model(&gtk::StringList::new(&kinds.each_ref().map(String::as_str)))
            .build();
        let button = |icon: &str, tip: &str| {
            let button = gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tip)
                .build();
            labelled(&button, tip);
            button
        };
        let add = button("list-add-symbolic", &tr("Add Images…"));
        let remove = button("list-remove-symbolic", &tr("Remove the Chosen Images"));
        let line = gtk::Box::builder()
            .spacing(2)
            .valign(gtk::Align::Center)
            .build();
        line.append(&add);
        line.append(&remove);
        let count = adw::ActionRow::builder().selectable(false).build();
        count.add_suffix(&line);
        // A click chooses, with Ctrl or Shift several (B-124-images AC-23).
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Multiple)
            .activate_on_single_click(false)
            .css_classes(["boxed-list"])
            .build();
        labelled(&list, &tr("Images"));
        list.append(&count);
        let description = adw::EntryRow::builder()
            .title(tr("Image Description"))
            .tooltip_text(tr("Describes the image shown for those who cannot see it"))
            .build();
        let group = |title: String, rows: &[&gtk::Widget]| {
            let group = adw::PreferencesGroup::builder().title(title).build();
            for row in rows {
                group.add(*row);
            }
            group
        };
        let this = Rc::new(Self {
            groups: [
                group(
                    tr("Appearance"),
                    &[
                        title.upcast_ref(),
                        caption.upcast_ref(),
                        caption_text.upcast_ref(),
                    ],
                ),
                group(tr("Images"), &[list.upcast_ref()]),
                group(tr("Image Description"), &[description.upcast_ref()]),
            ],
            title,
            caption,
            caption_text,
            list,
            images: RefCell::default(),
            listed: Cell::new(None),
            count,
            remove,
            description,
            described: Cell::new(None),
            editor,
            updating: Cell::new(false),
        });
        for (row, title) in [(&this.title, true), (&this.caption, false)] {
            let weak = Rc::downgrade(&this);
            row.connect_active_notify(move |row| {
                if let Some(editor) = weak.upgrade().and_then(|this| this.changed()) {
                    editor.show_captions(title, row.is_active());
                }
            });
        }
        let weak = Rc::downgrade(&this);
        this.caption_text.connect_selected_notify(move |row| {
            let each = row.selected() == 0;
            if let Some(editor) = weak.upgrade().and_then(|this| this.changed()) {
                editor.change_gallery("Caption for Each Image", |edit, id| {
                    edit.set_gallery_each_caption(id, each)
                });
            }
        });
        let weak = Rc::downgrade(&this);
        rows::connect_text(&this.description, move |text| {
            if let Some(this) = weak.upgrade() {
                this.describe(text);
            }
        });
        let weak = Rc::downgrade(&this);
        add.connect_clicked(move |_| {
            if let Some(editor) = weak.upgrade().and_then(|this| (this.editor)()) {
                editor.choose_gallery_images();
            }
        });
        let weak = Rc::downgrade(&this);
        this.remove.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            let (Some(editor), gone) = ((this.editor)(), this.chosen()) else {
                return;
            };
            if !gone.is_empty() {
                let name = match gone.len() {
                    1 => "Remove Image",
                    _ => "Remove Images",
                };
                editor.change_gallery(name, |edit, id| edit.remove_gallery_images(id, &gone));
            }
        });
        let weak = Rc::downgrade(&this);
        this.list.connect_selected_rows_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.choose();
            }
        });
        this.show(None);
        this
    }

    /// The groups, to put in the Inspector.
    pub fn groups(&self) -> Vec<gtk::Widget> {
        self.groups.iter().map(|g| g.clone().upcast()).collect()
    }

    /// The editor, when it is the user who changed a row.
    fn changed(&self) -> Option<crate::editing::TextEditor> {
        (self.editor)().filter(|_| !self.updating.get())
    }

    /// Describes the image that the row was about: another may show, or
    /// nothing be selected, once the row loses the focus.
    fn describe(&self, text: &str) {
        let Some(editor) = self.changed() else { return };
        let Some((id, gallery)) = editor.selected_gallery() else {
            return;
        };
        let at = gallery.shown_index();
        let text = text.trim();
        if self.described.get() == Some((id, at))
            && let Some(image) = gallery.shown_image()
            && image.description != text
        {
            editor.change_gallery("Image Description", |edit, id| {
                edit.set_gallery_description(id, at, text)
            });
        }
    }

    /// Moves an image to another place in the order of the gallery, and
    /// the focus with it when its row has it.
    fn move_image(&self, from: usize, to: usize) {
        let count = self.images.borrow().len();
        let Some(editor) = self.changed() else { return };
        if from == to || from >= count || to >= count {
            return;
        }
        let row = |at: usize| self.images.borrow().get(at).map(|r| r.row.clone());
        let focused = row(from).is_some_and(|row| row.has_focus());
        editor.change_gallery("Move Image", |edit, id| {
            edit.move_gallery_image(id, from, to)
        });
        if let Some(row) = row(to).filter(|_| focused) {
            row.grab_focus();
        }
    }

    /// The images whose rows are chosen.
    fn chosen(&self) -> BTreeSet<usize> {
        let images = self.images.borrow();
        let rows = images.iter().enumerate();
        rows.filter(|(_, image)| image.row.is_selected())
            .map(|(at, _)| at)
            .collect()
    }

    /// Shows the image whose row is chosen, when it is the only one.
    fn choose(&self) {
        let Some(editor) = self.changed() else { return };
        let chosen = self.chosen();
        self.remove.set_sensitive(!chosen.is_empty());
        let (1, Some(&at)) = (chosen.len(), chosen.first()) else {
            return;
        };
        let shown = editor.selected_gallery().map(|(_, g)| g.shown_index());
        if shown.is_some_and(|shown| shown != at) {
            editor.change_gallery("Show Image", |edit, id| edit.show_gallery_image(id, at));
        }
    }

    /// The row of the image at `index`: a drag or Alt and an arrow move
    /// it.
    fn image_row(self: &Rc<Self>, index: usize) -> ImageRow {
        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.set_cursor_from_name(Some("grab"));
        handle.set_tooltip_text(Some(&tr(
            "Drag to move the image, or press Alt+Up or Alt+Down",
        )));
        let thumbnail = gtk::Image::builder().pixel_size(THUMBNAIL.0).build();
        let shown = gtk::Label::builder()
            .label(tr("Shown"))
            .css_classes(["dim-label"])
            .build();
        let row = adw::ActionRow::builder().title_lines(1).build();
        // The first prefix is the nearest to the title.
        row.add_prefix(&thumbnail);
        row.add_prefix(&handle);
        row.add_suffix(&shown);
        let keys = gtk::ShortcutController::new();
        for (key, step) in [("<Alt>Up", -1), ("<Alt>Down", 1)] {
            let weak = Rc::downgrade(self);
            keys.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(key),
                Some(gtk::CallbackAction::new(move |_, _| {
                    if let (Some(this), Some(to)) = (weak.upgrade(), index.checked_add_signed(step))
                    {
                        this.move_image(index, to);
                    }
                    glib::Propagation::Stop
                })),
            ));
        }
        row.add_controller(keys);
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        drag.connect_prepare(move |_, _, _| {
            Some(gdk::ContentProvider::for_value(
                &format!("{DRAGGED}{index}").to_value(),
            ))
        });
        let icon = thumbnail.downgrade();
        drag.connect_drag_begin(move |drag, _| {
            drag.set_icon(icon.upgrade().and_then(|i| i.paintable()).as_ref(), 0, 0);
        });
        row.add_controller(drag);
        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        let target = row.downgrade();
        drop.connect_drop(move |drop, value, _, y| {
            let (Some(this), Some(target)) = (weak.upgrade(), target.upgrade()) else {
                return false;
            };
            let count = this.images.borrow().len();
            let Some(from) = crate::formatting::dragged_index(drop, value, DRAGGED, count) else {
                return false;
            };
            this.move_image(
                from,
                dropped_at(from, index, y > f64::from(target.height()) / 2.0),
            );
            true
        });
        row.add_controller(drop);
        ImageRow {
            row,
            thumbnail,
            shown,
            picture: RefCell::default(),
        }
    }

    /// Shows the images of the gallery `id` in the rows of the list, as
    /// many as they are. Those chosen stay so while the rows and the image
    /// shown stay the same; images just added are chosen, and otherwise the
    /// one shown is.
    fn list(self: &Rc<Self>, id: NodeId, gallery: &Gallery) {
        let count = gallery.images.len();
        let had = self.images.borrow().len();
        for gone in self.images.borrow_mut().drain(count.min(had)..) {
            self.list.remove(&gone.row);
        }
        if count > had {
            for index in had..count {
                let row = self.image_row(index);
                // The row of + and − stays the last.
                self.list.insert(&row.row, index as i32);
                self.images.borrow_mut().push(row);
            }
        }
        let shown = gallery.shown_index();
        let before = self.listed.replace(Some((id, shown)));
        let mut same = before.is_some_and(|(was, _)| was == id) && count >= had;
        for (index, (image, row)) in gallery
            .images
            .iter()
            .zip(self.images.borrow().iter())
            .enumerate()
        {
            let picture = &image.picture;
            if row.picture.borrow().as_ref() != Some(picture) {
                same &= index >= had;
                let small = bullet_pictures::thumbnail(picture, THUMBNAIL.0, THUMBNAIL.1);
                row.thumbnail.set_paintable(small.as_ref());
                row.picture.replace(Some(picture.clone()));
            }
            let name = picture.name.as_deref();
            let number = tr("Image {number}").replace("{number}", &(index + 1).to_string());
            // The title of a row is markup.
            let title = glib::markup_escape_text(name.unwrap_or(&number));
            row.row.set_title(&title);
            row.row.set_tooltip_text(name);
            row.shown.set_visible(index == shown);
        }
        let choose = if same && count > had && shown == had {
            Some(had..count)
        } else if same && count == had && before == Some((id, shown)) {
            None
        } else {
            Some(shown..shown + 1)
        };
        if let Some(choose) = choose {
            for (index, image) in self.images.borrow().iter().enumerate() {
                if choose.contains(&index) {
                    self.list.select_row(Some(&image.row));
                } else {
                    self.list.unselect_row(&image.row);
                }
            }
        }
        if count == 0 {
            self.count.set_title(&tr("No Images"));
            self.count
                .set_subtitle(&tr("Add images with +, or drop them on the gallery"));
        } else {
            let said = trn("{n} image", "{n} images", count as u64);
            self.count
                .set_title(&said.replace("{n}", &count.to_string()));
            self.count.set_subtitle("");
        }
        self.remove.set_sensitive(!self.chosen().is_empty());
    }

    /// Shows the selected gallery, or hides the groups when none is.
    pub fn show(self: &Rc<Self>, info: Option<&ObjectInfo>) {
        let shown = info.and_then(|info| match &info.object.kind {
            ObjectKind::Gallery(gallery) => Some((info, gallery)),
            _ => None,
        });
        for group in &self.groups {
            group.set_visible(shown.is_some());
        }
        let Some((info, gallery)) = shown else { return };
        let editable = info.count == 1 && !info.object.locked;
        for group in &self.groups {
            group.set_sensitive(editable);
        }
        self.updating.set(true);
        self.title
            .set_active(info.object.shown_caption(true).is_some());
        let caption = info.object.shown_caption(false).is_some();
        self.caption.set_active(caption);
        self.caption_text.set_sensitive(caption);
        self.caption_text
            .set_selected(u32::from(!gallery.each_caption));
        self.list(info.object.id, gallery);
        let image = gallery.shown_image();
        self.described
            .set(image.map(|_| (info.object.id, gallery.shown_index())));
        let description = image.map_or("", |image| image.description.as_str());
        if self.description.text() != description {
            self.description.set_text(description);
        }
        self.description.set_sensitive(image.is_some());
        self.updating.set(false);
    }
}

/// The place of an item dropped on the one at `on`, before it or after.
pub(crate) fn dropped_at(from: usize, on: usize, after: bool) -> usize {
    let before = on + usize::from(after);
    if before > from { before - 1 } else { before }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::TextEditor;
    use crate::view::DocumentView;
    use desk_model::Document;

    /// A picture of one color, with the name of its file.
    fn picture(name: &str, side: i32) -> Picture {
        let surface =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, side, side).unwrap();
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        let mut picture = Picture::from_png(png).unwrap();
        picture.name = Some(name.into());
        picture
    }

    #[test]
    fn w111_t158_s098_the_gallery_tab_lists_shows_moves_and_takes_out_images() {
        crate::with_gtk(|| {
            // On a page, on a sheet and on a slide.
            for document in [
                Document::new_word_processing(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                lists_shows_moves_and_takes_out(document);
            }
        });
    }

    fn lists_shows_moves_and_takes_out(document: Document) {
        let editor = TextEditor::new(&DocumentView::new(), document);
        let of = editor.clone();
        let pane = GalleryGroup::new(Rc::new(move || Some(of.clone())));
        let show = || pane.show(editor.object_info().as_ref());
        editor.insert_gallery();
        show();
        // As Pages inserts it (PS-1642), and it stays upright (PS-1644).
        assert!(!editor.object_info().unwrap().turns);
        assert!(!pane.title.is_active() && pane.caption.is_active());
        assert_eq!(pane.caption_text.selected(), 0);
        assert_eq!(pane.count.title(), "No Images");
        assert!(!pane.remove.is_sensitive() && !pane.description.is_sensitive());

        editor.add_gallery_pictures(vec![
            picture("sun & sea.png", 60),
            picture("team.png", 61),
            picture("harbor.png", 62),
        ]);
        show();
        // The names of the rows, and the one that is shown.
        let rows = || {
            show();
            let images = pane.images.borrow();
            let names: Vec<String> = images.iter().map(|r| r.row.title().into()).collect();
            let shown = images.iter().position(|r| r.shown.get_visible());
            (names.join(" "), shown)
        };
        let listed = |names: &str, shown| assert_eq!(rows(), (names.to_owned(), Some(shown)));
        listed("sun &amp; sea.png team.png harbor.png", 0);
        assert_eq!(pane.count.title(), "3 images");

        // Those added are all chosen, and a click on a row chooses it alone
        // and shows its image. The page stays when another is added.
        let row = |at: usize| pane.images.borrow()[at].row.clone();
        let chosen = || Vec::from_iter(pane.chosen());
        assert_eq!(chosen(), [0, 1, 2]);
        let click = |at: usize| {
            pane.updating.set(true);
            pane.list.unselect_all();
            pane.updating.set(false);
            pane.list.select_row(Some(&row(at)));
        };
        click(1);
        listed("sun &amp; sea.png team.png harbor.png", 1);
        pane.list.select_row(Some(&row(2)));
        listed("sun &amp; sea.png team.png harbor.png", 1);
        assert_eq!(chosen(), [1, 2]);
        // The image moved stays shown, and chosen alone.
        pane.move_image(1, 2);
        listed("sun &amp; sea.png harbor.png team.png", 2);
        assert_eq!(chosen(), [2]);
        pane.move_image(2, 3);
        listed("sun &amp; sea.png harbor.png team.png", 2);

        // The description goes to the image that the row was about.
        pane.describe(" The team ");
        show();
        assert_eq!(pane.description.text(), "The team");
        editor.change_gallery("Show Image", |edit, id| edit.show_gallery_image(id, 0));
        pane.describe("The team, late");
        let (_, gallery) = editor.selected_gallery().unwrap();
        assert_eq!(gallery.images[0].description, "");
        assert_eq!(gallery.images[2].description, "The team");

        // − takes out the images chosen, and undo brings them back.
        show();
        assert_eq!(chosen(), [0]);
        pane.list.select_row(Some(&row(1)));
        pane.remove.emit_clicked();
        listed("team.png", 0);
        assert_eq!(pane.count.title(), "1 image");
        editor.undo();
        listed("sun &amp; sea.png harbor.png team.png", 0);
        assert_eq!(chosen(), [0]);
        pane.list.unselect_all();
        assert!(!pane.remove.is_sensitive(), "none is chosen");
        // More go after the last one, and the page shows the first of them.
        editor.add_gallery_pictures(vec![picture("a.png", 63), picture("b.png", 64)]);
        listed("sun &amp; sea.png harbor.png team.png a.png b.png", 3);
        assert_eq!(chosen(), [3, 4]);
        editor.undo();
        listed("sun &amp; sea.png harbor.png team.png", 0);

        // One caption for all, and none.
        pane.caption_text.set_selected(1);
        assert!(!editor.selected_gallery().unwrap().1.each_caption);
        pane.caption.set_active(false);
        show();
        assert!(!pane.caption.is_active() && !pane.caption_text.is_sensitive());
    }

    #[test]
    fn w111_an_image_drops_before_or_after_the_row_it_is_over() {
        assert_eq!(dropped_at(0, 2, false), 1);
        assert_eq!(dropped_at(0, 2, true), 2);
        assert_eq!(dropped_at(2, 0, false), 0);
        assert_eq!(dropped_at(2, 0, true), 1);
        assert_eq!(dropped_at(1, 1, false), 1);
        assert_eq!(dropped_at(1, 1, true), 1);
    }
}

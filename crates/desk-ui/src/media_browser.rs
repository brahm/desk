// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Media Browser of Pages (INT-14): the photos, music and movies in
//! the folders of the user, and in folders added to it, found by name.
//! An item is dragged to the page, or put there with a double click. It is
//! a pane at the side of the document window, which it shares with the
//! Inspector, in place of a window of its own (H of the interface plan).
//! In the Flatpak, the folders of the user are open to it read only; a
//! folder added comes through the portal of the file chooser.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};

use crate::i18n::tr;

/// How deep in a folder the browser looks.
const DEPTH: usize = 4;

/// The most items a kind of media shows.
const MOST: usize = 2_000;

/// How large the pictures of the photos and movies are, in pixels.
const TILE: i32 = 96;

/// The most pixels that a photo has for the browser to show it; a larger
/// one has the icon of its kind. A small file can say that it has billions
/// of them, and all are in memory while it is read (B-188).
const MOST_PIXELS: i64 = 100_000_000;

/// A kind of media, a page of the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Photos,
    Music,
    Movies,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Photos, Self::Music, Self::Movies];

    /// Whether a file is one of the kind, by its extension.
    pub(crate) fn holds(self, path: &Path) -> bool {
        let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        let extension = extension.to_ascii_lowercase();
        let known: &[&str] = match self {
            Self::Photos => &[
                "png", "jpg", "jpeg", "gif", "tif", "tiff", "bmp", "webp", "pdf",
            ],
            Self::Music => &["mp3", "m4a", "aac", "aif", "aiff", "wav", "ogg", "oga"],
            Self::Movies => &["mov", "mp4", "m4v", "webm", "mkv", "ogv"],
        };
        known.contains(&extension.as_str())
    }

    /// The folder of the user that holds the kind.
    fn folder(self) -> Option<PathBuf> {
        glib::user_special_dir(match self {
            Self::Photos => glib::UserDirectory::Pictures,
            Self::Music => glib::UserDirectory::Music,
            Self::Movies => glib::UserDirectory::Videos,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Photos => "photos",
            Self::Music => "music",
            Self::Movies => "movies",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Photos => tr("Photos"),
            Self::Music => tr("Music"),
            Self::Movies => tr("Movies"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Photos => "image-x-generic-symbolic",
            Self::Music => "audio-x-generic-symbolic",
            Self::Movies => "video-x-generic-symbolic",
        }
    }
}

/// The files of a kind in folders, up to [`DEPTH`] deep and [`MOST`] of
/// them, sorted by name; hidden files and folders are left out.
pub(crate) fn found(kind: Kind, folders: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(kind: Kind, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if out.len() >= MOST {
                return;
            }
            let hidden = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_none_or(|n| n.starts_with('.'));
            if hidden {
                continue;
            }
            if path.is_dir() {
                if depth > 0 {
                    walk(kind, &path, depth - 1, out);
                }
            } else if kind.holds(&path) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for folder in folders {
        walk(kind, folder, DEPTH, &mut out);
    }
    out.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    out.dedup();
    out
}

/// A page of the browser: the files of a kind, found by name.
struct Page {
    kind: Kind,
    /// The folders it looks in: that of the user and those added.
    folders: RefCell<Vec<PathBuf>>,
    files: gtk::StringList,
}

/// The Media Browser of a window.
pub struct MediaBrowser {
    root: gtk::Box,
    stack: adw::ViewStack,
    pages: Vec<Rc<Page>>,
}

impl MediaBrowser {
    /// The browser, which puts an activated item on the page with
    /// `insert`.
    pub fn new(insert: impl Fn(&gio::File) + 'static) -> Rc<Self> {
        let insert: Rc<dyn Fn(&gio::File)> = Rc::new(insert);
        let stack = adw::ViewStack::builder().vexpand(true).build();
        let mut pages = Vec::new();
        for kind in Kind::ALL {
            let (page, widget) = page(kind, insert.clone());
            stack
                .add_titled(&widget, Some(kind.name()), &kind.title())
                .set_icon_name(Some(kind.icon()));
            pages.push(page);
        }
        let switcher = adw::InlineViewSwitcher::builder()
            .stack(&stack)
            .hexpand(true)
            .display_mode(adw::InlineViewSwitcherDisplayMode::Icons)
            .build();
        let add = gtk::Button::builder()
            .icon_name("folder-new-symbolic")
            .tooltip_text(tr("Add Folder…"))
            .css_classes(["flat"])
            .build();
        add.update_property(&[gtk::accessible::Property::Label(&tr("Add Folder…"))]);
        let heading = gtk::Label::builder()
            .label(tr("Media Browser"))
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["title-4"])
            .build();
        let top = gtk::Box::builder()
            .spacing(6)
            .margin_top(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        top.append(&heading);
        top.append(&add);
        let bar = gtk::Box::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_top(6)
            .build();
        bar.append(&switcher);
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        root.update_property(&[gtk::accessible::Property::Label(&tr("Media Browser"))]);
        root.append(&top);
        root.append(&bar);
        root.append(&stack);
        let this = Rc::new(Self { root, stack, pages });
        let weak = Rc::downgrade(&this);
        add.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.add_folder();
            }
        });
        let weak = Rc::downgrade(&this);
        this.root.connect_map(move |_| {
            if let Some(this) = weak.upgrade() {
                for page in &this.pages {
                    if page.files.n_items() == 0 {
                        refresh(page);
                    }
                }
            }
        });
        this
    }

    /// The pane, to put at the side of the window.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Asks for a folder to look in for the kind of media shown.
    fn add_folder(self: &Rc<Self>) {
        let name = self.stack.visible_child_name();
        let Some(page) = self
            .pages
            .iter()
            .find(|p| Some(p.kind.name()) == name.as_deref())
            .cloned()
        else {
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title(tr("Add a Folder"))
            .modal(true)
            .build();
        let parent = self.root.root().and_downcast::<gtk::Window>();
        dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, move |result| {
            if let Some(path) = result.ok().and_then(|f| f.path()) {
                page.folders.borrow_mut().push(path);
                refresh(&page);
            }
        });
    }
}

/// Looks again for the files of a page, away from the interface.
fn refresh(page: &Rc<Page>) {
    let folders = page.folders.borrow().clone();
    let kind = page.kind;
    let page = page.clone();
    glib::spawn_future_local(async move {
        let Ok(files) = gio::spawn_blocking(move || found(kind, &folders)).await else {
            return;
        };
        let paths: Vec<String> = files
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let names: Vec<&str> = paths.iter().map(String::as_str).collect();
        page.files.splice(0, page.files.n_items(), &names);
    });
}

/// The name of a file of a path, as the browser shows it.
fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// The photo of a file at `side` pixels at most, its right way up; none
/// for a file that is no picture or has more than [`MOST_PIXELS`]. It runs
/// away from the thread of the window.
fn thumbnail(path: &Path, side: i32) -> Option<gdk::MemoryTexture> {
    let (_, width, height) = gdk_pixbuf::Pixbuf::file_info(path)?;
    if i64::from(width) * i64::from(height) > MOST_PIXELS {
        return None;
    }
    // A picture smaller than the tile keeps its size.
    let side = side.min(width.max(height));
    let photo = gdk_pixbuf::Pixbuf::from_file_at_scale(path, side, side, true).ok()?;
    let photo = photo.apply_embedded_orientation().unwrap_or(photo);
    let format = if photo.has_alpha() {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    Some(gdk::MemoryTexture::new(
        photo.width(),
        photo.height(),
        format,
        &photo.read_pixel_bytes(),
        photo.rowstride() as usize,
    ))
}

/// The photos that wait to be read, one at a time and the last asked for
/// first, as those are the ones on the screen.
#[derive(Default)]
struct Reading {
    waiting: RefCell<Vec<(gtk::Box, glib::GString)>>,
    running: Cell<bool>,
}

impl Reading {
    /// Reads the photo at `path` for `tile`, unless the tile shows another
    /// file when its turn comes.
    fn ask(self: &Rc<Self>, tile: gtk::Box, path: glib::GString) {
        self.waiting.borrow_mut().push((tile, path));
        if self.running.replace(true) {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            loop {
                let next = this.waiting.borrow_mut().pop();
                let Some((tile, path)) = next else { break };
                let shows = |tile: &gtk::Box| tile.tooltip_text().as_ref() == Some(&path);
                if !shows(&tile) {
                    continue;
                }
                // A tile grows by up to a half to fill its row.
                let side = TILE * 3 / 2 * tile.scale_factor();
                let file = PathBuf::from(path.as_str());
                let read = gio::spawn_blocking(move || thumbnail(&file, side));
                if let Ok(Some(photo)) = read.await
                    && shows(&tile)
                    && let Some(picture) = tile.first_child().and_downcast::<gtk::Picture>()
                {
                    picture.set_content_fit(gtk::ContentFit::Contain);
                    picture.set_paintable(Some(&photo));
                }
            }
            this.running.set(false);
        });
    }
}

/// A page of the browser for a kind, with the widget that shows it.
fn page(kind: Kind, insert: Rc<dyn Fn(&gio::File)>) -> (Rc<Page>, gtk::Widget) {
    let files = gtk::StringList::new(&[]);
    let search = gtk::SearchEntry::builder()
        .placeholder_text(tr("Search"))
        .margin_start(6)
        .margin_end(6)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    let filter = {
        let search = search.clone();
        gtk::CustomFilter::new(move |item| {
            let text = search.text().to_lowercase();
            item.downcast_ref::<gtk::StringObject>()
                .is_some_and(|s| file_name(&s.string()).to_lowercase().contains(&text))
        })
    };
    {
        let filter = filter.clone();
        search.connect_search_changed(move |_| filter.changed(gtk::FilterChange::Different));
    }
    let model = gtk::FilterListModel::new(Some(files.clone()), Some(filter.clone()));
    let selection = gtk::SingleSelection::new(Some(model));
    let reading = Rc::new(Reading::default());
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let picture = gtk::Picture::builder()
            .width_request(TILE)
            .height_request(TILE)
            .build();
        let label = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .max_width_chars(14)
            .build();
        tile.append(&picture);
        tile.append(&label);
        // Dragged to the page, as a file.
        let drag = gtk::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        {
            let tile = tile.clone();
            drag.connect_prepare(move |_, _, _| {
                let path = tile.tooltip_text()?;
                let files = gdk::FileList::from_array(&[gio::File::for_path(path.as_str())]);
                Some(gdk::ContentProvider::for_value(&files.to_value()))
            });
        }
        tile.add_controller(drag);
        item.set_child(Some(&tile));
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let (Some(tile), Some(path)) = (
            item.child().and_downcast::<gtk::Box>(),
            item.item()
                .and_downcast::<gtk::StringObject>()
                .map(|s| s.string()),
        ) else {
            return;
        };
        tile.set_tooltip_text(Some(&path));
        let (Some(picture), Some(label)) = (
            tile.first_child().and_downcast::<gtk::Picture>(),
            tile.last_child().and_downcast::<gtk::Label>(),
        ) else {
            return;
        };
        label.set_label(&file_name(&path));
        let icon = gtk::IconTheme::for_display(&tile.display()).lookup_icon(
            kind.icon(),
            &[],
            TILE / 2,
            1,
            gtk::TextDirection::None,
            gtk::IconLookupFlags::empty(),
        );
        picture.set_content_fit(gtk::ContentFit::ScaleDown);
        picture.set_paintable(Some(&icon));
        if kind == Kind::Photos && !path.to_lowercase().ends_with(".pdf") {
            reading.ask(tile, path);
        }
    });
    let grid = gtk::GridView::builder()
        .model(&selection)
        .factory(&factory)
        .max_columns(6)
        .single_click_activate(false)
        .build();
    let activated = selection.clone();
    grid.connect_activate(move |_, position| {
        if let Some(path) = activated
            .item(position)
            .and_downcast::<gtk::StringObject>()
            .map(|s| s.string())
        {
            insert(&gio::File::for_path(path.as_str()));
        }
    });
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&grid)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&search);
    content.append(&scrolled);
    let page = Rc::new(Page {
        kind,
        folders: RefCell::new(kind.folder().into_iter().collect()),
        files,
    });
    (page, content.upcast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b188_a_photo_is_read_at_the_size_of_its_tile_and_one_too_large_is_not() {
        let root = std::env::temp_dir().join(format!("desk-thumbnails-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        // A PNG that says its size, with no more than its header.
        let header = |width: u32, height: u32| {
            let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            png.extend(width.to_be_bytes());
            png.extend(height.to_be_bytes());
            png.extend([8, 2, 0, 0, 0]);
            png
        };
        let photo = root.join("photo.png");
        let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, 640, 320);
        let mut file = std::fs::File::create(&photo).unwrap();
        surface.unwrap().write_to_png(&mut file).unwrap();
        let read = thumbnail(&photo, TILE).unwrap();
        assert_eq!((read.width(), read.height()), (96, 48));
        let small = thumbnail(&photo, 2_000).unwrap();
        assert_eq!((small.width(), small.height()), (640, 320));
        let huge = root.join("huge.png");
        std::fs::write(&huge, header(60_000, 60_000)).unwrap();
        assert!(thumbnail(&huge, TILE).is_none());
        std::fs::write(&huge, b"not a picture").unwrap();
        assert!(thumbnail(&huge, TILE).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn int_14_the_browser_finds_the_media_of_each_kind_in_its_folders() {
        let root = std::env::temp_dir().join(format!("desk-media-browser-{}", std::process::id()));
        let deep = root.join("trip").join("day one");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(root.join(".cache")).unwrap();
        for name in [
            "Beach.JPG",
            "trip/day one/Sunset.png",
            "trip/song.mp3",
            "clip.mov",
            "notes.txt",
            ".cache/hidden.png",
        ] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        let names = |kind| {
            found(kind, std::slice::from_ref(&root))
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Kind::Photos), ["Beach.JPG", "Sunset.png"]);
        assert_eq!(names(Kind::Music), ["song.mp3"]);
        assert_eq!(names(Kind::Movies), ["clip.mov"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

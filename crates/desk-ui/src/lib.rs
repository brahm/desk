// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Interface shared by Desk Writer, Desk Tables and Desk Slides.
//!
//! The document area, the Inspector, the toolbars, the template chooser, the
//! font and color panels and the Media Browser, built with GTK 4 and
//! Libadwaita. This is the only library that depends on GTK. It re-exports
//! [`gtk`] and [`adw`] so that the apps build against the same versions.
//!
//! So far a window opens a document and shows its pages, with zoom and the
//! Warnings window, but cannot edit it yet.

pub use adw;
pub mod app_area;
#[cfg(any(test, feature = "testing"))]
pub mod menu_keys;
pub use gtk;

mod access;
mod adjust_dialog;
mod area;
mod arrange_pane;
mod auto_numbers;
mod bullet_pictures;
mod canvas_objects;
mod captured_pages;
mod cell_fill;
mod cell_format_pane;
mod change_bubble;
mod chart_commands;
mod chart_data;
mod chart_pane;
mod chart_styles;
mod chart_types;
mod color_popover;
pub mod commands;
mod comments_page;
mod compose;
mod contents_page;
mod custom_format;
mod desktop_contacts;
mod document_controls;
mod drawing_bar;
mod drawing_pane;
mod drop_cap_pane;
mod drop_cap_styles;
mod editing;
mod effects;
mod equation_editor;
mod equation_pane;
mod export;
mod export_dialog;
mod eyedropper;
mod fields;
mod fill_rows;
mod find;
mod fonts;
mod format_pane;
mod formatting;
mod formula_field;
mod frozen;
mod function_words;
mod functions_pane;
mod gallery_pane;
pub mod geometry;
mod gradient_bar;
mod graphic_pane;
mod grip;
mod headers_pane;
pub mod i18n;
mod icons;
pub mod import_warnings;
mod inspector;
mod item_menu;
mod language_region;
mod layout_pane;
mod levels_bar;
mod line_button;
mod line_spacing;
mod line_store;
mod links;
mod links_pane;
mod lists_pane;
mod mail_merge;
mod media;
mod media_browser;
mod media_pane;
mod model_pane;
mod more_pane;
mod nav_sidebar;
mod notes_pane;
mod object_bar;
mod object_styles_pane;
mod object_text_pane;
mod objects_pane;
mod optimize;
mod outline_view;
mod page_templates;
mod page_templates_pane;
mod paragraph_borders;
mod password;
mod pattern_field;
mod phonetic_popover;
mod picture_pane;
mod playback;
mod preferences;
mod profile;
mod properties;
mod ready;
mod ready_fills;
mod record_dialog;
mod recorder;
mod recovery;
mod reduce;
mod reference_tabs;
mod replace_file;
mod review_bar;
mod rows;
mod ruler;
mod rules_pane;
mod saved_fills;
mod shape_library;
mod shape_pane;
mod shape_popover;
pub mod shortcuts;
mod spelling;
mod spelling_page;
mod style_looks;
mod styles_drawer;
mod styles_popover;
mod surface_comments;
mod tab_stops;
mod table_lines;
mod table_pane;
mod table_styles;
mod tabs;
mod templates;
pub mod text_nav;
mod thumbnails;
mod trim_bar;
mod undo_names;
mod versions;
mod view;
mod warnings;
mod waveform;
mod window;
mod writing_tools;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Once;

use adw::prelude::*;
use desk_text::{FontChoice, FontMatch, TextSystem};
use gtk::gio;

pub use desk_model::files::{OpenError, Opened, Protection};
pub use desk_model::{Document, Fragment, Object};
use i18n::tr;
pub use view::DocumentView;
use window::DocumentWindow;

/// Resource path of the icons built into the apps, which follow the layout
/// of the `hicolor` icon theme.
const ICONS: &str = "/br/com/brahm/Desk/icons";

/// What the shared interface needs to know about an app.
#[derive(Debug, Clone, Copy)]
pub struct AppInfo {
    /// Application ID, which names the app on D-Bus and in Flatpak, and
    /// names its icons.
    pub id: &'static str,
    /// Name shown to people, such as "Desk Writer".
    pub name: &'static str,
    /// Version shown in the About dialog.
    pub version: &'static str,
    /// The AppStream metadata of the app, once it has any, whose newest
    /// release What's New of the About dialog shows (INT-23).
    pub metainfo: Option<&'static str>,
}

/// A Libadwaita row with a number from `lower` to `upper`, in steps of 1.
///
/// Libadwaita 1.10 gives its spin row the role Presentation, with which
/// GTK leaves out the row and all in it, so a screen reader found no
/// number: the row is a group here (L-011).
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that gives the row a role"
)]
pub fn spin_row(title: &str, lower: f64, upper: f64) -> adw::SpinRow {
    adw::SpinRow::builder()
        .title(title)
        .accessible_role(gtk::AccessibleRole::Group)
        .adjustment(&gtk::Adjustment::new(lower, lower, upper, 1.0, 5.0, 0.0))
        .build()
}

/// Opens the guide of an app, at its first page, in the help browser of
/// the desktop; a desktop without one says so.
///
/// In the Flatpak the guide is under `/app/share/help`, which the Yelp of
/// the desktop does not see, and `help:` goes to it through the portal:
/// the Yelp of the GNOME runtime, in the sandbox, reads it instead, as
/// the runtime ships Yelp for this.
fn show_help(app: &adw::Application, info: AppInfo) {
    let uri = format!("help:{}", info.id);
    let window = app.active_window();
    let sandboxed = Path::new("/.flatpak-info").exists();
    if sandboxed && gtk::glib::find_program_in_path("yelp").is_some() {
        let started = gio::AppInfo::create_from_commandline(
            "yelp",
            Some("Yelp"),
            gio::AppInfoCreateFlags::SUPPORTS_URIS,
        )
        .and_then(|yelp| yelp.launch_uris(&[uri.as_str()], gio::AppLaunchContext::NONE));
        match started {
            Ok(()) => return,
            Err(error) => gtk::glib::g_warning!("desk", "cannot start Yelp: {error}"),
        }
    }
    let parent = window.clone();
    gtk::UriLauncher::new(&uri).launch(window.as_ref(), gio::Cancellable::NONE, move |result| {
        let Err(error) = result else { return };
        // Closing the chooser of an app is not a failure.
        if error.matches(gtk::DialogError::Dismissed) || error.matches(gio::IOErrorEnum::Cancelled)
        {
            return;
        }
        gtk::glib::g_warning!("desk", "cannot open the help: {error}");
        let dialog = adw::AlertDialog::new(
            Some(&tr("Cannot Open Help")),
            Some(&tr(
                "The help browser of the desktop, Yelp, is needed to read the guide.",
            )),
        );
        dialog.add_response("close", &tr("_Close"));
        dialog.present(parent.as_ref());
    });
}

/// Reads a document, with the password to open it when it has one
/// (W026).
pub type OpenFn = fn(&Path, Option<&str>) -> Result<Opened, OpenError>;

/// How an app opens documents.
pub struct Opener {
    /// The kinds of document it opens, for the filters of the Open dialog:
    /// a name, and the patterns of the file names.
    pub filters: &'static [(&'static str, &'static [&'static str])],
    /// Reads a document, with the password to open it when it has one.
    pub open: OpenFn,
    /// The kind of file it saves: a name, and the extension of the file.
    pub saves: (&'static str, &'static str),
    /// Writes a document as the bytes of a file of that kind, with a
    /// preview of its first page as a PNG image when there is one.
    pub save: SaveFn,
    /// How it puts objects on the clipboard for the other apps of Desk,
    /// and reads theirs (IOP-27, IOP-28).
    pub objects: Option<ObjectsFormat>,
    /// Writes a document as a Word document, for File > Export To > Word
    /// (W172); none when the app does not export to Word.
    pub word: Option<WordFn>,
    /// Writes a document as an EPUB book, for File > Export To > EPUB
    /// (W032, W174); none when the app does not export to EPUB.
    pub epub: Option<EpubFn>,
    /// Reads the tables of a spreadsheet of ODF, as the source of a mail
    /// merge (MAL-05); none when the app merges no mail.
    pub merge_tables: Option<MergeTablesFn>,
    /// The kind of template it saves, for File > Save as Template and My
    /// Templates of the template chooser (W023, DOC-13); none when the app
    /// saves no templates.
    pub template: Option<TemplateFormat>,
}

/// The templates an app saves (W023, DOC-13).
#[derive(Clone, Copy)]
pub struct TemplateFormat {
    /// The name of the kind of file, for the Save dialog.
    pub name: &'static str,
    /// The extension of its files.
    pub extension: &'static str,
    /// Its media type, for the filter of the Save dialog.
    pub media_type: &'static str,
    /// Writes a document as a template, with a preview of its first page
    /// as a PNG image when there is one, encrypted with the password of
    /// the document when it has one (W026).
    pub save: SaveFn,
    /// The preview of the first page that the template file keeps, a PNG
    /// image, read without the rest of the file.
    pub thumbnail: fn(&Path) -> Option<Vec<u8>>,
    /// The title of the chooser.
    pub title: &'static str,
    /// The line under it, which names the formats the app opens.
    pub about: &'static str,
    /// The sections of the templates of the app, the first one Basic,
    /// whose first template Ctrl+N starts from until the preference says
    /// otherwise (SF-13 AC-12).
    pub sections: &'static [TemplateSection],
    /// Makes a new document from one of them, by its target.
    pub start: fn(&str) -> Document,
}

/// A section of the template chooser: its title and its templates.
pub struct TemplateSection {
    /// Its title.
    pub title: &'static str,
    /// Its templates, in the order of their cards.
    pub templates: &'static [StartTemplate],
}

/// A template that comes with an app.
pub struct StartTemplate {
    /// What `win.new-from-template` and the preference call it.
    pub target: &'static str,
    /// The name under its card.
    pub name: &'static str,
    /// How its card is drawn.
    pub look: Look,
}

/// How the card of a template is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A blank page.
    Page,
    /// A page with a band across it, for a page layout.
    Layout,
    /// A picture of the first page, for a sheet of paper on its side.
    Picture,
    /// The rows of a table.
    Table,
    /// A blank slide.
    Slide,
}

/// Writes a document as an EPUB book, as it was asked for, with pictures
/// of what a book cannot hold and of the pages.
pub type EpubFn = fn(&Document, &EpubSettings, &EpubPictures) -> Result<Vec<u8>, String>;

/// What the EPUB export asks for (EXP-09).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EpubSettings {
    /// The title of the book.
    pub title: String,
    /// Its author.
    pub author: String,
    /// Whether the first page of the document is the cover.
    pub first_page_cover: bool,
    /// A picture, PNG or JPEG, for the cover; none for no cover unless
    /// the first page is.
    pub cover: Option<Vec<u8>>,
    /// Whether each page of the book is a page of the document, rather
    /// than text that flows.
    pub fixed: bool,
    /// Whether a reader shows the pages of a fixed layout two by two.
    pub two_pages: bool,
    /// The category of the book, empty for none.
    pub category: String,
    /// Its language, as a BCP 47 tag.
    pub language: String,
    /// Whether its table of contents lists the styles that the tables of
    /// contents of the document list.
    pub use_toc: bool,
    /// Whether the fonts go inside.
    pub embed_fonts: bool,
}

/// The file of a font, by family, weight and italic.
pub type FontFile<'a> = dyn Fn(&str, u16, bool) -> Option<Vec<u8>> + 'a;

/// What the EPUB export takes from the window beside the document.
pub struct EpubPictures<'a> {
    /// Pictures of objects, and where the pages start.
    pub pictures: ExportPictures<'a>,
    /// The pages as SVG, when the book needs them.
    pub pages: &'a [Vec<u8>],
    /// The size of each of the pages, in points.
    pub page_sizes: &'a [(f64, f64)],
    /// The paragraph at the top of the second page, where the text after
    /// a cover of the first page starts.
    pub text_start: Option<desk_model::NodeId>,
    /// The file of a font, by family, weight and italic.
    pub font: &'a FontFile<'a>,
    /// When the book is made, as `2026-11-29T12:00:00Z`.
    pub modified: &'a str,
}

/// Writes a document as a Word document, with pictures of what Word
/// cannot hold, and a password to open it when one is given (EXP-08).
pub type WordFn = fn(&Document, &ExportPictures, Option<&str>) -> Result<Vec<u8>, String>;

/// What an export takes from the window beside the document: pictures of
/// objects as they look, and where its pages start.
pub struct ExportPictures<'a> {
    /// A PNG of an object as it shows, by its identifier.
    pub picture: &'a dyn Fn(desk_model::NodeId) -> Option<Vec<u8>>,
    /// The paragraph of the body at the top of each page.
    pub page_starts: &'a [desk_model::NodeId],
    /// The number of the page each paragraph of the body starts on, as
    /// it is written there.
    pub page_numbers: &'a std::collections::HashMap<desk_model::NodeId, String>,
}

/// Objects and styled text on the clipboard between the apps of Desk
/// (IOP-17, IOP-25, IOP-27, IOP-28).
#[derive(Clone, Copy)]
pub struct ObjectsFormat {
    /// The media type of the bytes.
    pub media_type: &'static str,
    /// The bytes of objects of a document.
    pub write: fn(&Document, &[Object]) -> Result<Vec<u8>, String>,
    /// A document with the objects of the bytes, whose styles their text
    /// names.
    pub read: fn(&[u8]) -> Result<Document, String>,
    /// The media type of text copied with its styles (IOP-17, IOP-25).
    pub text_type: &'static str,
    /// The bytes of text copied with its styles.
    pub write_text: fn(&desk_model::Fragment) -> Result<Vec<u8>, String>,
    /// The text with its styles of the bytes.
    pub read_text: fn(&[u8]) -> Result<desk_model::Fragment, String>,
    /// The media types of formatted text of other programs that the app
    /// reads, the better first (TXT-04).
    pub foreign_text_types: &'static [&'static str],
    /// The formatted text of another program, by its media type.
    pub read_foreign_text: fn(&str, &[u8]) -> Result<desk_model::Fragment, String>,
    /// What puts text copied with its styles on the clipboard for other
    /// programs: media types with their bytes, the better first (TXT-04).
    pub write_foreign_text: ForeignTextFn,
    /// Whether the app keeps the named styles of text pasted in it; one
    /// that does not, as Numbers and Keynote, keeps their look only.
    pub named_styles: bool,
}

/// Writes text copied with its styles as other programs read it: media
/// types with their bytes.
pub type ForeignTextFn = fn(&desk_model::Fragment) -> Result<Vec<(&'static str, Vec<u8>)>, String>;

static OBJECTS_FORMAT: std::sync::OnceLock<ObjectsFormat> = std::sync::OnceLock::new();

/// How objects go on the clipboard between the apps of Desk, if the app
/// says.
pub(crate) fn objects_format() -> Option<ObjectsFormat> {
    OBJECTS_FORMAT.get().copied()
}

/// Reads the tables of a spreadsheet of ODF, of the bytes of its package
/// or of its flat XML.
pub type MergeTablesFn = fn(&[u8]) -> Result<Vec<desk_model::MergeTable>, String>;

static MERGE_TABLES: std::sync::OnceLock<MergeTablesFn> = std::sync::OnceLock::new();

/// Reads the tables of a spreadsheet with the filter that the app gave.
pub(crate) fn merge_tables(bytes: &[u8]) -> Result<Vec<desk_model::MergeTable>, String> {
    MERGE_TABLES.get().map_or_else(
        || Err("no filter reads spreadsheets".into()),
        |read| read(bytes),
    )
}

/// Writes a document as the bytes of a file, with a preview of its first
/// page as a PNG image when there is one, encrypted with a password when
/// one is given (W026).
pub type SaveFn = fn(&Document, Option<&[u8]>, Option<&Protection>) -> Result<Vec<u8>, String>;

/// The largest side of the preview saved in a document, in pixels.
pub(crate) const THUMBNAIL_SIZE: u32 = 256;

/// Writes a document to a file. It goes to a new file next to the old one,
/// which then takes its place, so that a failed save leaves the old file
/// as it was. A document with a password has no preview, which would show
/// its first page to anyone (W026).
pub(crate) fn save_document(
    opener: &Opener,
    document: &Document,
    first_page: Option<&desk_render::DisplayList>,
    protection: Option<&Protection>,
    path: &Path,
) -> Result<(), String> {
    let first_page = first_page.filter(|_| protection.is_none());
    let thumbnail = first_page.and_then(|page| {
        desk_render::Painter::new()
            .and_then(|mut painter| painter.thumbnail_png(page, THUMBNAIL_SIZE))
            .ok()
    });
    let bytes = (opener.save)(document, thumbnail.as_deref(), protection)?;
    write_replacing(path, &bytes).map_err(|e| e.to_string())
}

/// The file that `path` is, when it is a link to one: a document opened
/// by a link is saved in its file, and the link stays.
pub(crate) fn real_file(path: &Path) -> PathBuf {
    if path.is_symlink()
        && let Ok(real) = std::fs::canonicalize(path)
    {
        return real;
    }
    path.to_owned()
}

/// Writes a file whole or not at all: into a new file beside it, which
/// then takes its place.
///
/// The new file has a name no one can guess and is made, never opened if
/// it exists, so that in a folder others can write to a link put in its
/// place does not take the bytes or the permissions elsewhere; it is on
/// the disk before it takes the place of the file, so that a crash leaves
/// one or the other whole (review RV, batch 5).
pub(crate) fn write_replacing(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let (temporary, file) = temporary_beside(path)?;
    let result = Ok(file)
        .and_then(|mut file: std::fs::File| {
            file.write_all(bytes)?;
            // Keep the permissions of the file it replaces, or those of a
            // new file.
            let permissions = match std::fs::metadata(path) {
                Ok(old) => old.permissions(),
                Err(_) => std::os::unix::fs::PermissionsExt::from_mode(0o666 & !umask()),
            };
            file.set_permissions(permissions)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, path));
    match result {
        Ok(()) => {
            if let Some(folder) = path.parent().and_then(|p| std::fs::File::open(p).ok()) {
                let _ = folder.sync_all();
            }
            Ok(())
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// A new file beside `path`, of a name no one can guess that fits the
/// limit of a file name with the name of `path` in it, made only if no
/// file has that name.
fn temporary_beside(path: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    use std::os::unix::fs::OpenOptionsExt;
    // Names of up to 255 bytes, as most file systems take: the name of the
    // file is cut short to leave room for the dot and the suffix
    // (second review of RV batch 5).
    const NAME_MAX: usize = 255;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut kept = NAME_MAX - ".".len() - ".desk-".len() - 8;
    while !name.is_char_boundary(kept.min(name.len())) {
        kept -= 1;
    }
    let short = &name[..kept.min(name.len())];
    let mut tries = 0;
    loop {
        let token = gtk::glib::random_int();
        let temporary = path.with_file_name(format!(".{short}.desk-{token:08x}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
        {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && tries < 16 => {
                tries += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// The permissions that new files leave out, as the process set them.
fn umask() -> u32 {
    // Read from /proc, as setting it to read it races with other threads.
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|l| l.strip_prefix("Umask:"))
                .and_then(|v| u32::from_str_radix(v.trim(), 8).ok())
        })
        .unwrap_or(0o022)
}

/// A warning of the Warnings window (INT-22).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Warning {
    /// What it says.
    pub text: String,
    /// The family of a missing font that it is about, which can be
    /// replaced.
    pub font: Option<String>,
}

/// A document laid out for a window.
pub(crate) struct Shown {
    pub document: Document,
    pub warnings: Vec<Warning>,
    /// Whether something was left out, rather than only fonts replaced by
    /// others with the same metrics; then the Warnings window opens by
    /// itself, as in Pages.
    pub lossy: bool,
    /// Whether the reader left out content of the file, which saving over
    /// it would lose; a font replaced by another loses nothing (D-031).
    pub left_out: bool,
    /// Whether the file is a template, which opens as a new document.
    pub template: bool,
}

thread_local! {
    /// The fonts of the system, found once for all windows.
    static TEXT: RefCell<TextSystem> = RefCell::new(TextSystem::new());
}

/// Reads and lays out a document, with the password to open it when it
/// has one.
pub(crate) fn open_document(
    opener: &Opener,
    path: &Path,
    password: Option<&str>,
) -> Result<Shown, OpenError> {
    let Opened {
        document,
        log,
        template,
    } = (opener.open)(&package_of(path), password)?;
    let left_out = !log.is_empty();
    let mut lossy = left_out;
    let mut warnings: Vec<Warning> = log
        .entries()
        .iter()
        .map(|entry| Warning {
            text: import_warnings::describe(entry),
            font: None,
        })
        .collect();
    TEXT.with(|text| {
        let mut system = text.borrow_mut();
        system.forget_choices();
        desk_layout::paginate(&document, &mut system);
        for choice in system.substitutions() {
            lossy |= choice.kind != FontMatch::Metric;
            warnings.push(Warning {
                text: substitution(&choice),
                font: Some(choice.requested.to_string()),
            });
        }
    });
    Ok(Shown {
        document,
        warnings,
        lossy,
        left_out,
        template,
    })
}

/// Calls `f` with the fonts of the system.
pub(crate) fn with_text_system<T>(f: impl FnOnce(&mut TextSystem) -> T) -> T {
    TEXT.with(|text| f(&mut text.borrow_mut()))
}

/// Lays out a document on pages, with the fonts of the system.
pub(crate) fn lay_out(document: &Document) -> desk_layout::DocumentLayout {
    TEXT.with(|text| desk_layout::paginate(document, &mut text.borrow_mut()))
}

/// Lays out a document in Screen View, `width` points wide at a Text
/// Size of `zoom` (PXV-01).
pub(crate) fn lay_out_screen(
    document: &Document,
    width: f64,
    zoom: f64,
) -> desk_layout::DocumentLayout {
    TEXT.with(|text| desk_layout::paginate_screen(document, width, zoom, &mut text.borrow_mut()))
}

/// The document a path names. A Pages document can be a package folder,
/// which the Open dialog cannot pick, so picking the index inside it opens
/// the package.
pub fn package_of(path: &Path) -> PathBuf {
    let is_index = path
        .file_name()
        .is_some_and(|n| n == "index.xml.gz" || n == "index.xml" || n == "Index.zip");
    match path.parent() {
        Some(parent)
            if is_index
                && parent.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("pages") || e.eq_ignore_ascii_case("template")
                }) =>
        {
            parent.to_owned()
        }
        _ => path.to_owned(),
    }
}

/// A font substitution, in one sentence (DOC-05).
pub fn substitution(choice: &FontChoice) -> String {
    let sentence = match choice.kind {
        FontMatch::Metric => tr(
            "The font {requested} is not installed, so {used} is used, which has the same metrics.",
        ),
        FontMatch::Style => tr(
            "The font {requested} is not installed, so {used} is used, which looks alike; lines may break elsewhere.",
        ),
        FontMatch::Fallback | FontMatch::Installed => tr(
            "The font {requested} is not installed, so {used} is used; lines may break elsewhere.",
        ),
    };
    sentence
        .replace("{requested}", &choice.requested)
        .replace("{used}", &choice.used)
}

pub use editing::chart_references::plot_names;
#[cfg(feature = "testing")]
pub use editing::random::act_at_random;
pub use editing::{BarMenu, CellSelection, DraggedCalculation, TextEditor};
pub use inspector::Level;
pub use preferences::{Setting, calculations, show_calculation};
pub use profile::{CellsMenu, ContainerKind, Profile};
pub use templates::{TEXT_TEMPLATES, new_text, with_ready_styles};
// What the document area of an app builds with (B-165 AC-2).
pub use document_controls::{grouped, show_zoom, zoom_menu, zoom_pill};
pub use formatting::{labelled, set_state};
pub use nav_sidebar::WIDTH as SIDEBAR_WIDTH;
pub use table_styles::TableStylesPage;
pub use undo_names::{redo_label, undo_label};
pub use window::{
    append_author_colors, bar_menu, cells_menu, formula_menu, guides_menu, line_menu, window_menus,
};

/// Runs the app of `profile` until its last window closes, and returns
/// its exit code (B-165 AC-1).
pub fn run(profile: &'static Profile) -> gtk::glib::ExitCode {
    let (info, opener) = (profile.info, profile.files);
    register_icons();
    if let Some(format) = opener.and_then(|o| o.objects) {
        let _ = OBJECTS_FORMAT.set(format);
    }
    if let Some(read) = opener.and_then(|o| o.merge_tables) {
        let _ = MERGE_TABLES.set(read);
    }
    let mut flags = gio::ApplicationFlags::empty();
    if opener.is_some() {
        flags |= gio::ApplicationFlags::HANDLES_OPEN;
    }
    let app = adw::Application::builder()
        .application_id(info.id)
        .flags(flags)
        .build();

    app.connect_startup(move |app| {
        gtk::Window::set_default_icon_name(info.id);
        // Hebrew and Persian mirror the windows (GNM-08).
        if i18n::interface_is_rtl() {
            gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
        }
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_resource_path(ICONS);
            // Their names depend on the direction, set above.
            icons::hold(&display);
        }
        media::remove_old_files(&gtk::glib::user_cache_dir());
        load_css();
        load_comment_css();
        add_actions(app, profile);
        // The text fields compose dead keys on Wayland without an input
        // method (B-111).
        app.connect_window_added(|_, window| compose::attach(window));
        set_keys(app, profile);
    });
    app.connect_activate(move |app| {
        let window = DocumentWindow::new(app, profile);
        window.show();
        offer_recovery(app, profile, &window);
    });
    // Files opened from outside: by double click, from the recent files or
    // by dropping them on the icon of the app (DOC-03).
    app.connect_open(move |app, files, _| {
        let Some(opener) = opener else { return };
        for file in files {
            if let Some(path) = file.path() {
                open_in_window(app, profile, opener, &path);
            }
        }
        if let Some(window) = DocumentWindow::last() {
            offer_recovery(app, profile, &window);
        }
    });

    app.run()
}

/// Sets the keys of the commands of the register (B-168 AC-5): the
/// shared ones, then those of the app. A key of the app is taken from a
/// command of the pages that had it, such as Ctrl+Shift+T, the styles of
/// Desk Writer and the table styles of Desk Tables (B-165 AC-11).
fn set_keys(app: &adw::Application, profile: &Profile) {
    let actions = |commands: &'static [commands::Command]| {
        commands
            .iter()
            .filter(|c| profile.binds(c.needs))
            .filter_map(|c| Some((c.action?, c.keys)))
            .collect::<Vec<_>>()
    };
    for (action, keys) in actions(commands::SHARED) {
        app.set_accels_for_action(action, keys);
    }
    set_profile_keys(app, &actions(profile.commands));
}

fn set_profile_keys(app: &adw::Application, keys: &[(&str, &[&str])]) {
    for (action, accels) in keys {
        for accel in *accels {
            // GTK gives the keys back in its own spelling, so two names of
            // one key are compared parsed.
            let key = gtk::accelerator_parse(*accel);
            for other in app.actions_for_accel(accel) {
                if other == *action {
                    continue;
                }
                let kept: Vec<String> = app
                    .accels_for_action(&other)
                    .iter()
                    .filter(|a| gtk::accelerator_parse(a.as_str()) != key)
                    .map(ToString::to_string)
                    .collect();
                let kept: Vec<&str> = kept.iter().map(String::as_str).collect();
                app.set_accels_for_action(&other, &kept);
            }
        }
        app.set_accels_for_action(action, accels);
    }
}

/// The style of the document area: the pages stand out on a darker
/// backdrop, in the light and the dark style, under rulers that look like
/// the bars of the window.
fn load_css() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        // The colors are the named ones of Adwaita, which follow the
        // accent, the dark style and high contrast. The section chosen in
        // the thumbnails has an outline and no fill, as in Pages
        // (EST-17), in the accent color in place of its yellow. The
        // controls over the document are pills of the osd style (GNM-13).
        &(crate::surface_comments::css() + crate::pattern_field::CSS + &crate::formula_field::css() + ".desk-document { background-color: color-mix(in srgb, var(--window-fg-color) 10%, transparent); }\n\
         .desk-ruler { background-color: var(--headerbar-bg-color); \
         box-shadow: inset 0 -1px color-mix(in srgb, var(--window-fg-color) 15%, transparent); }\n\
         .desk-thumb-section { padding: 2px; border: 2px solid transparent; border-radius: 5px; }\n\
         .desk-thumb-section.selected { border-color: var(--accent-color); }\n\
         .desk-thumb-page { background-color: white; box-shadow: 1px 1.5px rgba(0, 0, 0, 0.12); }\n\
         .desk-thumb-page.selected { outline: 2px solid var(--accent-color); outline-offset: 2px; }\n\
         .desk-inspector-tabs toggle { padding: 0 4px; min-width: 0; }\n\
         .desk-inspector-tabs indicatorbin { padding: 0; margin: 0; }\n\
         .desk-plain-list > button { background: none; box-shadow: none; font-weight: normal; \
         padding-left: 0; padding-right: 0; }\n\
         .desk-fill { padding: 3px; min-width: 0; min-height: 0; }\n\
         .desk-vertical image { -gtk-icon-transform: rotate(90deg); }\n\
         .desk-shapes { background: none; }\n\
         .desk-shapes > row { padding: 0; background: none; }\n\
         .desk-guesses > row:selected { background: none; color: inherit; }\n\
         .desk-rule-look { border-radius: 6px; }\n\
         .desk-chart-sample { background: white; border-radius: 6px; padding: 5px 6px; }\n\
         .desk-chart-name { min-height: 0; padding-top: 4px; padding-bottom: 4px; \
         background-color: var(--popover-bg-color); color: var(--popover-fg-color); }\n\
         .desk-chart-data { border-radius: 999px; padding: 2px 12px; min-height: 0; \
         font-size: smaller; }\n\
         .desk-osd-pill { border-radius: 999px; padding: 2px 6px; }\n\
         .desk-object-bar { border-radius: 12px; padding: 6px 10px; }\n\
         .desk-histogram { border-radius: 8px; \
         background-color: color-mix(in srgb, currentColor 6%, transparent); }\n\
         .desk-level:focus-visible { outline: 2px solid var(--accent-color); border-radius: 4px; }\n\
         .desk-template { padding: 9px; }\n\
         .desk-templates > flowboxchild { padding: 0; }\n\
         .desk-template-page { background-color: white; border-radius: 3px; \
         box-shadow: 0 1px 3px 1px color-mix(in srgb, black 20%, transparent); }\n\
         .desk-template-layout { background-image: linear-gradient(to bottom, \
         transparent 18px, color-mix(in srgb, var(--accent-bg-color) 25%, transparent) 18px, \
         color-mix(in srgb, var(--accent-bg-color) 25%, transparent) 80px, transparent 80px); }\n\
         .desk-template-table { background-image: linear-gradient(to bottom, #3d5471 17px, \
         transparent 17px), repeating-linear-gradient(to bottom, transparent 2.3px, \
         #ecf0f4 2.3px 17px, transparent 17px 29.3px); }"),
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// The size of the text of the comments, in the sidebar and on the page,
/// which Text Size of the Preferences sets (REV-08).
fn load_comment_css() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&comment_css(preferences::get().comment_size));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let shown = std::cell::Cell::new(preferences::get().comment_size);
    preferences::connect_changed(move |p| {
        if shown.replace(p.comment_size) != p.comment_size {
            provider.load_from_string(&comment_css(p.comment_size));
        }
    });
}

/// The style that gives the comments `size` points of the Mac, which are
/// pixels in GTK; the captions and headings of a card keep their
/// proportion to it.
fn comment_css(size: u32) -> String {
    format!(".desk-comments, .desk-comment-bubble {{ font-size: {size}px; }}")
}

/// Opens a document in an empty window, or in a new one. A file that is
/// open already shows where it is: two documents of one file would save
/// themselves over each other (D-108).
fn open_in_window(
    app: &adw::Application,
    profile: &'static Profile,
    opener: &'static Opener,
    path: &Path,
) {
    if let Some(window) = DocumentWindow::find_file(path) {
        window.show_again(opener, path);
        return;
    }
    let window = DocumentWindow::find_empty().unwrap_or_else(|| DocumentWindow::new(app, profile));
    window.show();
    window.load(opener, path);
}

/// Whether `name` is one of the icons built into the apps: a full color app
/// icon, named after the application ID, or its symbolic version, whose name
/// ends in `-symbolic`.
pub fn has_icon(name: &str) -> bool {
    register_icons();
    ["scalable", "symbolic"].iter().any(|dir| {
        let path = format!("{ICONS}/{dir}/apps/{name}.svg");
        gio::resources_get_info(&path, gio::ResourceLookupFlags::NONE).is_ok()
    })
}

/// Registers the icons that the build script compiled into the app.
fn register_icons() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        gio::resources_register_include!("icons.gresource")
            .expect("the build script makes a valid resource bundle");
    });
}

fn add_actions(app: &adw::Application, profile: &'static Profile) {
    let (info, opener) = (profile.info, profile.files);
    let about = gio::ActionEntry::builder("about")
        .activate(move |app: &adw::Application, _, _| show_about(app, info))
        .build();
    // Each window asks to save its changes as it closes, and the app ends
    // with the last one (DOC-18).
    let close_all = |app: &adw::Application| {
        for window in app.windows() {
            window.close();
        }
    };
    let quit = gio::ActionEntry::builder("quit")
        .activate(move |app: &adw::Application, _, _| close_all(app))
        .build();
    let close_windows = gio::ActionEntry::builder("close-all")
        .activate(move |app: &adw::Application, _, _| close_all(app))
        .build();
    let new_window = gio::ActionEntry::builder("new-window")
        .activate(move |app: &adw::Application, _, _| {
            DocumentWindow::new_window(app, profile).show();
        })
        .build();
    // A new document in a tab of the window in front: Desk Slides, until
    // it opens files, starts a presentation in it.
    let new_tab = gio::ActionEntry::builder("new-tab")
        .activate(move |app: &adw::Application, _, _| {
            DocumentWindow::new(app, profile).show();
        })
        .build();
    // Ctrl+N starts a document from the template of the preference For
    // New Documents, Blank until it is changed, or shows the template
    // chooser; a new window shows the chooser (INT-01, W019).
    let new_document = gio::ActionEntry::builder("new-document")
        .activate(move |app: &adw::Application, _, _| {
            let window = DocumentWindow::new(app, profile);
            window.new_as_preferred();
            window.show();
        })
        .build();
    let preferences = gio::ActionEntry::builder("preferences")
        .activate(move |app: &adw::Application, _, _| {
            if let Some(window) = app.active_window() {
                preferences::show_for(&window, profile);
            }
        })
        .build();
    if profile.guide {
        let help = gio::ActionEntry::builder("help")
            .activate(move |app: &adw::Application, _, _| show_help(app, info))
            .build();
        app.add_action_entries([help]);
    }
    app.add_action_entries([
        about,
        quit,
        close_windows,
        new_window,
        new_tab,
        new_document,
        preferences,
    ]);
    if let Some(opener) = opener {
        let open = gio::ActionEntry::builder("open")
            .activate(move |app: &adw::Application, _, _| show_open_dialog(app, profile, opener))
            .build();
        // Open Recent in the main menu names a document by its URI.
        let open_recent = gio::ActionEntry::builder("open-recent")
            .parameter_type(Some(gtk::glib::VariantTy::STRING))
            .activate(move |app: &adw::Application, _, uri| {
                if let Some(path) = uri
                    .and_then(|u| u.get::<String>())
                    .and_then(|u| gio::File::for_uri(&u).path())
                {
                    open_in_window(app, profile, opener, &path);
                }
            })
            .build();
        app.add_action_entries([open, open_recent]);
        app.add_action(&window::clear_recent_action(opener.filters));
    }
}

thread_local! {
    /// Whether the drafts that a crash left were offered already.
    static RECOVERY_OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Offers back, once, the documents whose recovery drafts a crash left:
/// Recover opens each in a window as a new document, Discard drops them.
fn offer_recovery(
    app: &adw::Application,
    profile: &'static Profile,
    over: &std::rc::Rc<DocumentWindow>,
) {
    let info = profile.info;
    let Some(opener) = profile.files else {
        return;
    };
    if RECOVERY_OFFERED.with(|o| o.replace(true)) {
        return;
    }
    let drafts = recovery::leftovers(opener.saves.1);
    if drafts.is_empty() {
        return;
    }
    let names: Vec<String> = drafts
        .iter()
        .map(|d| d.name())
        .map(|n| if n.is_empty() { tr("Untitled") } else { n })
        .collect();
    let dialog = adw::AlertDialog::new(
        Some(&tr("Recover Unsaved Changes?")),
        Some(
            // The message shows no count, so it says one or many rather
            // than taking the plural form of the count, which in
            // Slovenian or Russian is the singular for 101 or 21.
            &if drafts.len() == 1 {
                tr("{app} closed unexpectedly. The changes to this document were kept: {names}.")
            } else {
                tr("{app} closed unexpectedly. The changes to these documents were kept: {names}.")
            }
            .replace("{app}", info.name)
            .replace("{names}", &names.join(", ")),
        ),
    );
    dialog.add_response("discard", &tr("_Discard"));
    dialog.add_response("recover", &tr("_Recover"));
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("recover", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("recover"));
    dialog.set_close_response("recover");
    let app = app.clone();
    let first = over.clone();
    dialog.choose(
        Some(&over.window()),
        gio::Cancellable::NONE,
        move |response| {
            if response == "discard" {
                for draft in &drafts {
                    draft.remove();
                }
                return;
            }
            for draft in &drafts {
                let window = if first.is_empty() {
                    first.clone()
                } else {
                    DocumentWindow::new(&app, profile)
                };
                if window.recover(draft) {
                    window.show();
                }
            }
        },
    );
}

/// The Open dialog, through the file chooser portal in Flatpak (DOC-03).
fn show_open_dialog(app: &adw::Application, profile: &'static Profile, opener: &'static Opener) {
    let (filters, all) = document_filters(opener);
    let dialog = gtk::FileDialog::builder()
        .title(tr("Open a Document"))
        .modal(true)
        .filters(&filters)
        .default_filter(&all)
        .build();
    let app = app.clone();
    let parent = app.active_window();
    dialog.open_multiple(parent.as_ref(), gio::Cancellable::NONE, move |result| {
        let Ok(files) = result else { return };
        for file in files.iter::<gio::File>().flatten() {
            if let Some(path) = file.path() {
                open_in_window(&app, profile, opener, &path);
            }
        }
    });
}

/// The filters of the documents that an app opens, and the one of all of
/// them, which comes first.
pub(crate) fn document_filters(opener: &Opener) -> (gio::ListStore, gtk::FileFilter) {
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    let all = gtk::FileFilter::new();
    all.set_name(Some(&tr("All Documents")));
    for (name, patterns) in opener.filters {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&tr(name)));
        for pattern in *patterns {
            filter.add_suffix(pattern);
            all.add_suffix(pattern);
        }
        filters.append(&filter);
    }
    // The index inside a package of Pages, which opens the package: of
    // Pages '09, and of the current Pages (W169).
    all.add_pattern("index.xml.gz");
    all.add_pattern("Index.zip");
    filters.insert(0, &all);
    (filters, all)
}

/// The version and the description of the newest release that AppStream
/// metadata lists, the first one.
fn newest_release(metainfo: &str) -> Option<(&str, &str)> {
    let (_, release) = metainfo.split_once("<release version=\"")?;
    let (version, rest) = release.split_once('"')?;
    let (release, _) = rest.split_once("</release>")?;
    let (_, description) = release.split_once("<description>")?;
    let (description, _) = description.split_once("</description>")?;
    Some((version, description.trim()))
}

fn show_about(app: &adw::Application, info: AppInfo) {
    let dialog = adw::AboutDialog::builder()
        .application_name(info.name)
        .application_icon(info.id)
        .version(info.version)
        .developer_name("Desk contributors")
        .copyright("© 2026 Desk contributors")
        .license_type(gtk::License::Gpl30)
        .website("https://github.com/brahm/desk")
        .issue_url("https://github.com/brahm/desk/issues")
        .build();
    if let Some((version, notes)) = info.metainfo.and_then(newest_release) {
        dialog.set_release_notes_version(version);
        dialog.set_release_notes(notes);
    }
    dialog.present(app.active_window().as_ref());
}

/// Runs a test that makes widgets on the one thread that GTK lives on in
/// the tests, as GTK takes one thread only; none when there is no display
/// to start GTK on.
#[cfg(test)]
pub(crate) fn with_gtk<R: Send + 'static>(
    f: impl FnOnce() -> R + Send + std::panic::UnwindSafe + 'static,
) -> Option<R> {
    use std::sync::mpsc;
    type Job = Box<dyn FnOnce() + Send>;
    static GTK: std::sync::OnceLock<Option<std::sync::Mutex<mpsc::Sender<Job>>>> =
        std::sync::OnceLock::new();
    let sender = GTK.get_or_init(|| {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (started, start) = mpsc::channel();
        std::thread::spawn(move || {
            let ok = gtk::init().is_ok();
            let _ = started.send(ok);
            if ok {
                for job in queue {
                    job();
                }
            }
        });
        start
            .recv()
            .unwrap_or(false)
            .then(|| std::sync::Mutex::new(jobs))
    });
    let sender = sender.as_ref()?;
    let (done, result) = mpsc::channel();
    let job: Job = Box::new(move || {
        let _ = done.send(std::panic::catch_unwind(f));
    });
    sender.lock().unwrap().send(job).unwrap();
    match result.recv().unwrap() {
        Ok(r) => Some(r),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_23_what_is_new_is_the_newest_release_of_the_metadata() {
        let metainfo = include_str!("../../../data/br.com.brahm.Desk.Writer.metainfo.xml");
        let (version, notes) = newest_release(metainfo).unwrap();
        let first = metainfo.find("<release version=").unwrap();
        assert!(metainfo[first..].starts_with(&format!("<release version=\"{version}\"")));
        assert!(
            notes.starts_with("<p>") && notes.ends_with("</ul>"),
            "{notes}"
        );
        assert!(!notes.contains("release"));
        assert_eq!(newest_release("<component/>"), None);
    }

    #[test]
    fn nint_07_a_key_of_the_app_leaves_the_command_of_the_pages_that_had_it() {
        // Ctrl+Shift+T is the styles of Desk Writer and the table styles of
        // Desk Tables: one key, one command (B-165 AC-11).
        let found = with_gtk(|| {
            let app = adw::Application::new(None::<&str>, gio::ApplicationFlags::NON_UNIQUE);
            app.set_accels_for_action("win.styles-drawer", &["<Control><Shift>t", "<Alt>s"]);
            set_profile_keys(&app, &[("win.table-styles", &["<Control><Shift>t"])]);
            (
                app.actions_for_accel("<Control><Shift>t")
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>(),
                app.accels_for_action("win.styles-drawer")
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>(),
            )
        });
        match found {
            Some((with_key, styles)) => {
                assert_eq!(with_key, ["win.table-styles"]);
                assert_eq!(styles, ["<Alt>s"]);
            }
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn rev_08_the_comments_take_the_size_of_text_size() {
        // In the sidebar and in the bubble on the page alike.
        let sizes = with_gtk(|| {
            let display = gtk::gdk::Display::default().expect("a display");
            let provider = gtk::CssProvider::new();
            provider.load_from_string(&comment_css(22));
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            let sizes = ["desk-comments", "desk-comment-bubble", "other"].map(|class| {
                let label = gtk::Label::new(Some("A comment"));
                let list = gtk::Box::builder().css_classes([class]).build();
                list.append(&label);
                let font = label.pango_context().font_description().expect("a font");
                (font.is_size_absolute(), font.size() / gtk::pango::SCALE)
            });
            gtk::style_context_remove_provider_for_display(&display, &provider);
            sizes
        });
        match sizes {
            Some(sizes) => {
                assert_eq!(sizes[0], (true, 22));
                assert_eq!(sizes[1], (true, 22));
                assert_ne!(sizes[2].1, 22);
            }
            None => assert!(std::env::var_os("CI").is_none(), "no display in CI"),
        }
    }

    #[test]
    fn doc_11_a_document_opened_by_a_link_is_saved_in_its_file() {
        // Audit of C1: the save put a file in the place of the link, and
        // the file it named kept the old text.
        let folder = std::env::temp_dir().join(format!("desk-link-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let folder = std::fs::canonicalize(&folder).unwrap();
        let (file, link) = (folder.join("Letter.odt"), folder.join("Link.odt"));
        std::fs::write(&file, "x").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(real_file(&link), file);
        assert_eq!(real_file(&file), file);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(real_file(&link), link);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_is_written_whole_without_following_links() {
        // Review RV, batch 5: the file written first had a name anyone
        // could guess, and a link put there sent the bytes elsewhere.
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("desk-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a.odt");
        let elsewhere = folder.join("elsewhere");
        std::fs::write(&elsewhere, b"theirs").unwrap();
        // A link at the name the old code used.
        std::os::unix::fs::symlink(
            &elsewhere,
            folder.join(format!(".a.odt.desk-{}", std::process::id())),
        )
        .unwrap();
        write_replacing(&path, b"first").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_replacing(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(std::fs::read(&elsewhere).unwrap(), b"theirs");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        // Nothing is left beside it but the link.
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        // A name as long as a file system takes still saves (second review
        // of RV batch 5).
        let long = folder.join(format!("{}.odt", "é".repeat(125)));
        write_replacing(&long, b"long").unwrap();
        assert_eq!(std::fs::read(&long).unwrap(), b"long");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn doc_03_the_index_of_a_package_opens_the_package() {
        assert_eq!(
            package_of(Path::new("/d/Report.pages/index.xml.gz")),
            PathBuf::from("/d/Report.pages")
        );
        assert_eq!(
            package_of(Path::new("/d/Report.pages")),
            PathBuf::from("/d/Report.pages")
        );
        assert_eq!(
            package_of(Path::new("/d/Report.pages/Index.zip")),
            PathBuf::from("/d/Report.pages")
        );
        assert_eq!(
            package_of(Path::new("/d/other/index.xml.gz")),
            PathBuf::from("/d/other/index.xml.gz")
        );
    }

    #[test]
    fn doc_09_saving_replaces_the_file_and_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("desk-ui-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Letter.odt");
        std::fs::write(&path, b"old").unwrap();
        write_replacing(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["Letter.odt"]);
        // A folder that does not exist fails, and the error says why.
        assert!(write_replacing(&dir.join("missing/Letter.odt"), b"new").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

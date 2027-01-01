// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Export to PDF and Word and print, from the window (W031, W034, W172,
//! W173).
//!
//! What an export asks is in [`crate::export_dialog`]; the Save dialog
//! and what the files hold are here. Print uses the print dialog of GNOME, with a tab of
//! the document for Print comments and Print page backgrounds, as the
//! Pages section of the print dialog of macOS has them (EXP-03, EXP-04).
//! Both draw the same sheets (`desk_render::sheets`), so that a PDF and
//! a printed page look alike.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editing::TextEditor;
use crate::i18n::tr;

/// The Image Quality of the PDF export (EXP-05): the pictures as they
/// are, or made smaller to 150 or 72 dots an inch, as Pages '09 named
/// them and Pages 15.4 still offers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageQuality {
    /// At most 72 dots an inch.
    Good,
    /// At most 150 dots an inch.
    Better,
    /// As they are.
    #[default]
    Best,
}

impl ImageQuality {
    /// Every quality, in the order of the menu.
    pub const ALL: [Self; 3] = [Self::Good, Self::Better, Self::Best];

    /// Its name in the menu.
    pub fn label(self) -> String {
        match self {
            Self::Good => tr("Good"),
            Self::Better => tr("Better"),
            Self::Best => tr("Best"),
        }
    }

    /// The most pixels a point that pictures keep, none for all.
    pub fn pixels_per_point(self) -> Option<f64> {
        match self {
            Self::Good => Some(1.0),
            Self::Better => Some(150.0 / 72.0),
            Self::Best => None,
        }
    }
}

/// What a PDF is tagged with, for screen readers, by the menu
/// Accessibility of the PDF export (PS-1966).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accessibility {
    /// All but the cells of large tables.
    #[default]
    Default,
    /// All, the cells of large tables too.
    On,
    /// Nothing.
    Off,
}

impl Accessibility {
    /// The choices, in the order of the menu.
    pub const ALL: [Self; 3] = [Self::Default, Self::On, Self::Off];

    /// Its name in the menu.
    pub fn label(self) -> String {
        match self {
            Self::Default => tr("Default"),
            Self::On => tr("On"),
            Self::Off => tr("Off"),
        }
    }
}

/// What the PDF export was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PdfOptions {
    /// The quality of the pictures.
    pub quality: ImageQuality,
    /// Whether the comments go beside the pages.
    pub comments: bool,
    /// What it is tagged with.
    pub accessibility: Accessibility,
}

/// The sheets of a document as they print, with `options`, each with the
/// page it is of, and the outline of its PDF (W173).
pub(crate) fn sheets_and_outline(
    editor: &TextEditor,
    options: desk_render::PrintOptions,
    tagging: Option<&desk_render::Tagging>,
) -> (
    Vec<(usize, desk_render::DisplayList)>,
    Vec<desk_render::OutlineEntry>,
) {
    let local = crate::comments_page::author();
    let printed = editor.printed(&local, heading);
    let layout = editor.printed_layout();
    let mut system = desk_text::TextSystem::new();
    let document = editor.document();
    let pages = layout.pages.len();
    let links = desk_render::Links {
        document: &document,
        target: &|page, link| crate::editing::pdf_target(link, page, pages),
    };
    let sheets = desk_render::paged_sheets(
        &layout,
        &printed,
        options,
        tagging,
        Some(links),
        &mut system,
    );
    (sheets, printed.outline)
}

/// Who wrote a comment, and when, as the column beside the printed pages
/// writes them on two lines: the full date, as a printed page outlives
/// the day.
fn heading(author: &str, date: Option<&str>) -> (String, String) {
    let when = date.and_then(|date| {
        let local = glib::TimeZone::local();
        let date = glib::DateTime::from_iso8601(date, Some(&local)).ok()?;
        date.format("%e %B %Y, %R")
            .ok()
            .map(|t| t.trim().to_owned())
    });
    let author = if author.is_empty() {
        tr("Unknown author")
    } else {
        author.to_owned()
    };
    (author, when.unwrap_or_default())
}

/// The PDF of a document, as bytes, with a password to open it when one
/// is given (W173, EXP-08).
pub fn pdf_bytes(
    editor: &TextEditor,
    options: PdfOptions,
    password: Option<&str>,
) -> Result<Vec<u8>, String> {
    let tagging = (options.accessibility != Accessibility::Off)
        .then(|| editor.tagging(options.accessibility == Accessibility::On));
    let (sheets, outline) = sheets_and_outline(
        editor,
        desk_render::PrintOptions {
            comments: options.comments,
            ..desk_render::PrintOptions::default()
        },
        tagging.as_ref(),
    );
    let sheets: Vec<_> = sheets.into_iter().map(|(_, sheet)| sheet).collect();
    let mut painter = desk_render::Painter::new().map_err(|e| e.to_string())?;
    painter.set_image_resolution(options.quality.pixels_per_point());
    painter
        .export_pdf(
            &sheets,
            editor.document().metadata(),
            &outline,
            tagging.as_ref(),
            password,
        )
        .map_err(|e| e.to_string())
}

/// Asks for the picture of the cover of a book, PNG or JPEG.
pub fn ask_cover(
    window: &gtk::Window,
    folder: Option<&Path>,
    chosen: impl FnOnce(Vec<u8>) + 'static,
) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&tr("Pictures")));
    filter.add_mime_type("image/png");
    filter.add_mime_type("image/jpeg");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title(tr("Choose a Cover"))
        .modal(true)
        .filters(&filters)
        .default_filter(&filter)
        .build();
    if let Some(folder) = folder {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let parent = window.clone();
    dialog.open(Some(window), gio::Cancellable::NONE, move |result| {
        let Some(path) = result.ok().and_then(|file| file.path()) else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => chosen(bytes),
            Err(error) => {
                let alert = adw::AlertDialog::new(
                    Some(&tr("The Cover Could Not Be Read")),
                    Some(&error.to_string()),
                );
                alert.add_response("close", &tr("_Close"));
                alert.present(Some(&parent));
            }
        }
    });
}

/// A format that a document is exported to: what the Save dialog names
/// and filters.
#[derive(Clone, Copy)]
pub struct FileKind {
    /// The extension of its files, without the dot.
    pub extension: &'static str,
    /// Its media type.
    pub media_type: &'static str,
    /// The name of a kind of template, which a template is saved as
    /// (W023); none for an export.
    pub template: Option<&'static str>,
}

/// PDF.
pub const PDF: FileKind = FileKind {
    extension: "pdf",
    media_type: "application/pdf",
    template: None,
};

/// EPUB (W174).
pub const EPUB: FileKind = FileKind {
    extension: "epub",
    media_type: "application/epub+zip",
    template: None,
};

/// Word (W172).
pub const WORD: FileKind = FileKind {
    extension: "docx",
    media_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    template: None,
};

impl FileKind {
    /// The name of its files in the filter of the Save dialog.
    fn filter_name(self) -> String {
        if let Some(name) = self.template {
            return tr(name);
        }
        match self.extension {
            "pdf" => tr("PDF document"),
            "epub" => tr("EPUB book"),
            _ => tr("Word document"),
        }
    }

    /// The title of the Save dialog.
    fn title(self) -> String {
        if self.template.is_some() {
            return tr("Save as Template");
        }
        match self.extension {
            "pdf" => tr("Export to PDF"),
            "epub" => tr("Export to EPUB"),
            _ => tr("Export to Word"),
        }
    }
}

/// The Save dialog of an export, through the file chooser portal in
/// Flatpak.
pub fn ask_file(
    window: &gtk::Window,
    kind: FileKind,
    folder: Option<&Path>,
    stem: &str,
    chosen: impl FnOnce(PathBuf) + 'static,
) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&kind.filter_name()));
    filter.add_suffix(kind.extension);
    filter.add_mime_type(kind.media_type);
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title(kind.title())
        .modal(true)
        .filters(&filters)
        .default_filter(&filter)
        .initial_name(format!("{stem}.{}", kind.extension))
        .build();
    if let Some(folder) = folder {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let window = window.clone();
    dialog.save(
        Some(&window.clone()),
        gio::Cancellable::NONE,
        move |result| {
            let Some(path) = result.ok().and_then(|file| file.path()) else {
                return;
            };
            let (path, renamed) = with_extension(path, kind.extension);
            // The dialog asked before replacing the name typed, not the one
            // with the extension added.
            if renamed && path.exists() {
                confirm_replace(&window, path, chosen);
            } else {
                chosen(path);
            }
        },
    );
}

/// The path ending in `.extension`, with the extension added when it has
/// another or none, and whether it was added.
fn with_extension(path: PathBuf, extension: &str) -> (PathBuf, bool) {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return (path, false);
    }
    let mut name = path.clone().into_os_string();
    name.push(".");
    name.push(extension);
    (PathBuf::from(name), true)
}

/// The document as a Word document (W172), written by `write`: objects
/// that Word cannot hold go as pictures of how they look, drawn here.
pub fn docx_bytes(
    editor: &TextEditor,
    write: crate::WordFn,
    password: Option<&str>,
) -> Result<Vec<u8>, String> {
    with_pictures(editor, |document, pictures, _| {
        write(document, pictures, password)
    })
}

/// The document as an EPUB book (W032, W174), written by `write`: what a
/// book cannot hold goes as pictures of how it looks, and the pages as
/// SVG for a fixed layout and a cover of the first page.
pub fn epub_bytes(
    editor: &TextEditor,
    settings: &crate::EpubSettings,
    write: crate::EpubFn,
) -> Result<Vec<u8>, String> {
    with_pictures(editor, |document, pictures, layout| {
        let mut system = desk_text::TextSystem::new();
        let mut page_sizes = Vec::new();
        let pages: Vec<Vec<u8>> = if settings.fixed || settings.first_page_cover {
            // The pages as they show, without the marks of changes or the
            // column of comments.
            let sheets = desk_render::sheets(
                layout,
                &desk_render::Printed::default(),
                desk_render::PrintOptions {
                    backgrounds: true,
                    comments: false,
                },
                &mut system,
            );
            let mut painter = desk_render::Painter::new().map_err(|e| e.to_string())?;
            let count = if settings.fixed { sheets.len() } else { 1 };
            page_sizes = sheets
                .iter()
                .take(count)
                .map(|sheet| (f64::from(sheet.width), f64::from(sheet.height)))
                .collect();
            sheets
                .iter()
                .take(count)
                .map(|sheet| painter.svg_bytes(sheet).map_err(|e| e.to_string()))
                .collect::<Result<_, _>>()?
        } else {
            Vec::new()
        };
        // The paragraph at the top of the second page, even one that
        // goes on from the first.
        let text_start = layout
            .pages
            .get(1)
            .and_then(|page| page.lines.iter().map(|l| l.paragraph).min())
            .and_then(|index| document.body().iter().nth(index).map(|p| p.id()));
        let system = RefCell::new(system);
        let font = |family: &str, weight: u16, italic: bool| {
            system.borrow_mut().font_file(family, weight, italic)
        };
        let modified = glib::DateTime::now_utc()
            .and_then(|now| now.format("%Y-%m-%dT%H:%M:%SZ"))
            .map(|t| t.to_string())
            .unwrap_or_else(|_| "2026-01-01T00:00:00Z".to_owned());
        write(
            document,
            settings,
            &crate::EpubPictures {
                pictures: crate::ExportPictures {
                    picture: pictures.picture,
                    page_starts: pictures.page_starts,
                    page_numbers: pictures.page_numbers,
                },
                pages: &pages,
                page_sizes: &page_sizes,
                text_start,
                font: &font,
                modified: &modified,
            },
        )
    })
}

/// Calls `export` with the document, pictures of its objects as they
/// look, where its pages start and the layout of its pages.
fn with_pictures<R>(
    editor: &TextEditor,
    export: impl FnOnce(
        &desk_model::Document,
        &crate::ExportPictures,
        &desk_layout::DocumentLayout,
    ) -> R,
) -> R {
    let layout = editor.printed_layout();
    let document = editor.document();
    let body: Vec<desk_model::NodeId> = document.body().iter().map(|p| p.id()).collect();
    // The paragraph at the top of each page, which the objects fixed on
    // the page are anchored to in Word.
    let mut starts = Vec::with_capacity(layout.pages.len());
    let mut last = body.first().copied();
    for page in &layout.pages {
        // A paragraph that starts on the page, rather than one that goes
        // on from the page before: Word puts an object anchored to a
        // paragraph on the page where the paragraph starts.
        let starting = page
            .lines
            .iter()
            .filter(|l| l.line.range.start == 0)
            .map(|l| l.paragraph)
            .min();
        if let Some(first) = starting.or_else(|| page.lines.iter().map(|l| l.paragraph).min()) {
            last = body.get(first).copied().or(last);
        }
        if let Some(last) = last {
            starts.push(last);
        }
    }
    // The number of the page each paragraph starts on, as its section
    // writes it, which the page references of a table of contents show.
    let mut format = document.page_setup().section.number_format;
    let formats: Vec<desk_model::NumberFormat> = document
        .body()
        .iter()
        .enumerate()
        .map(|(i, paragraph)| {
            if i > 0
                && let Some(Some(start)) = &paragraph.attrs().start
                && let desk_model::Start::Section(section, _) = &**start
            {
                format = section.number_format;
            }
            format
        })
        .collect();
    let mut page_numbers = std::collections::HashMap::new();
    for page in &layout.pages {
        for line in &page.lines {
            if let (Some(id), Some(format)) =
                (body.get(line.paragraph), formats.get(line.paragraph))
            {
                page_numbers
                    .entry(*id)
                    .or_insert_with(|| format.write(page.number));
            }
        }
    }
    let painter = RefCell::new(desk_render::Painter::new().ok());
    let picture = |id: desk_model::NodeId| -> Option<Vec<u8>> {
        let placed = placed_object(&layout, id)?;
        let list = desk_render::DisplayList::of_object(placed);
        let mut painter = painter.borrow_mut();
        object_png(painter.as_mut()?, &list)
    };
    export(
        &document,
        &crate::ExportPictures {
            picture: &picture,
            page_starts: &starts,
            page_numbers: &page_numbers,
        },
        &layout,
    )
}

/// An object as it is placed on the pages, in a group too.
fn placed_object(
    layout: &desk_layout::DocumentLayout,
    id: desk_model::NodeId,
) -> Option<&desk_layout::PlacedObject> {
    fn find(
        placed: &desk_layout::PlacedObject,
        id: desk_model::NodeId,
    ) -> Option<&desk_layout::PlacedObject> {
        if placed.object.id == id {
            return Some(placed);
        }
        placed.children.iter().find_map(|c| find(c, id))
    }
    layout
        .pages
        .iter()
        .find_map(|page| page.objects.iter().find_map(|o| find(o, id)))
}

/// The picture of an object, at twice the pixels of its points, as large
/// as 4096 pixels on its longer side, for the pictures that a Word
/// document shows in place of what it cannot hold.
pub(crate) fn object_png(
    painter: &mut desk_render::Painter,
    list: &desk_render::DisplayList,
) -> Option<Vec<u8>> {
    let longest = f64::from(list.width.max(list.height)).max(1.0);
    let scale = (4096.0 / longest).min(2.0);
    let width = (f64::from(list.width) * scale).ceil().max(1.0) as i32;
    let height = (f64::from(list.height) * scale).ceil().max(1.0) as i32;
    let surface =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, width, height).ok()?;
    {
        let cr = gtk::cairo::Context::new(&surface).ok()?;
        cr.scale(scale, scale);
        painter.paint(&cr, list).ok()?;
    }
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Some(png)
}

/// Asks before a file that is already there is replaced.
fn confirm_replace(window: &gtk::Window, path: PathBuf, chosen: impl FnOnce(PathBuf) + 'static) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dialog = adw::AlertDialog::new(
        Some(&tr("Replace {name}?").replace("{name}", &name)),
        Some(&tr(
            "A file with this name already exists. Replacing it overwrites its contents.",
        )),
    );
    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.add_response("replace", &tr("_Replace"));
    dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let chosen = RefCell::new(Some(chosen));
    dialog.connect_response(None, move |_, response| {
        if response == "replace"
            && let Some(chosen) = chosen.borrow_mut().take()
        {
            chosen(path.clone());
        }
    });
    dialog.present(Some(window));
}

/// The pages that the print dialog offers by name (EXP-03), from 0.
#[derive(Clone, Debug, Default)]
pub struct Pages {
    /// The page in sight, for Current Page.
    pub current: Option<usize>,
    /// Those selected in the sidebar, for Selection.
    pub selected: Vec<usize>,
}

/// Prints the document with the print dialog of GNOME: the paper of the
/// document, every page, the one in sight, a range or those selected in
/// the sidebar, and in a tab of its own whether the
/// comments and the backgrounds of the pages print. `failed` is told
/// what went wrong, when printing fails.
pub fn print(
    window: &gtk::Window,
    editor: &TextEditor,
    name: &str,
    pages: Pages,
    failed: impl Fn(String) + 'static,
) {
    let painter = desk_render::Painter::new().map_err(|e| e.to_string());
    let operation = print_job(editor, name, pages, painter, failed);
    // The window stays usable while the job is made and sent.
    operation.set_allow_async(true);
    if let Err(error) = operation.run(gtk::PrintOperationAction::PrintDialog, Some(window)) {
        // Told through `failed` as well, when it ran.
        glib::g_warning!("desk", "printing failed: {error}");
    }
}

/// The print job of a document, ready to run, whose pages `painter`
/// paints.
fn print_job(
    editor: &TextEditor,
    name: &str,
    pages: Pages,
    painter: Result<desk_render::Painter, String>,
    failed: impl Fn(String) + 'static,
) -> gtk::PrintOperation {
    let operation = gtk::PrintOperation::new();
    operation.set_support_selection(true);
    operation.set_has_selection(!pages.selected.is_empty());
    if let Some(page) = pages.current {
        operation.set_current_page(i32::try_from(page).unwrap_or(0));
    }
    operation.set_job_name(name);
    operation.set_unit(gtk::Unit::Points);
    operation.set_use_full_page(true);
    operation.set_embed_page_setup(true);
    let layout = editor.printed_layout();
    let (width, height) = (layout.setup.width.to_pt(), layout.setup.height.to_pt());
    // Vertical text is laid out on the paper turned (W071).
    let (width, height) = if layout.setup.turns_text() {
        (height, width)
    } else {
        (width, height)
    };
    let setup = gtk::PageSetup::new();
    let paper = gtk::PaperSize::new_custom(
        "desk-document",
        &tr("Document"),
        width.min(height),
        width.max(height),
        gtk::Unit::Points,
    );
    setup.set_paper_size(&paper);
    setup.set_orientation(if width > height {
        gtk::PageOrientation::Landscape
    } else {
        gtk::PageOrientation::Portrait
    });
    operation.set_default_page_setup(Some(&setup));
    operation.set_custom_tab_label(Some(&tr("Document")));

    let options = Rc::new(Cell::new(desk_render::PrintOptions::default()));
    let has_comments = !editor.document().comments().is_empty();
    let checks: Rc<RefCell<Option<(gtk::CheckButton, gtk::CheckButton)>>> = Rc::default();
    {
        let checks = checks.clone();
        let options = options.clone();
        // Not connect_create_custom_widget: gtk4 0.11 drops the widget that
        // it returns before GTK takes it, and the tab never showed.
        operation.connect_local("create-custom-widget", false, move |_| {
            let comments = gtk::CheckButton::with_mnemonic(&tr("Print _comments"));
            comments.set_active(options.get().comments);
            comments.set_sensitive(has_comments);
            let backgrounds = gtk::CheckButton::with_mnemonic(&tr("Print page _backgrounds"));
            backgrounds.set_active(options.get().backgrounds);
            let column = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(6)
                .margin_top(12)
                .margin_bottom(12)
                .margin_start(12)
                .margin_end(12)
                .build();
            column.append(&comments);
            column.append(&backgrounds);
            *checks.borrow_mut() = Some((comments, backgrounds));
            Some(column.upcast::<glib::Object>().to_value())
        });
    }
    {
        let checks = checks.clone();
        let options = options.clone();
        operation.connect_custom_widget_apply(move |_, _| {
            if let Some((comments, backgrounds)) = checks.borrow().as_ref() {
                options.set(desk_render::PrintOptions {
                    comments: comments.is_active(),
                    backgrounds: backgrounds.is_active(),
                });
            }
        });
    }
    let sheets_of: Rc<RefCell<Vec<(usize, desk_render::DisplayList)>>> = Rc::default();
    {
        let editor = editor.clone();
        let sheets_of = sheets_of.clone();
        let options = options.clone();
        operation.connect_begin_print(move |operation, _| {
            // With the comments, a page whose column goes on is followed
            // by sheets of its own, which the range of the dialog counts
            // as pages too.
            let mut made = sheets_and_outline(&editor, options.get(), None).0;
            // With Selection, the job has the pages selected alone.
            if operation
                .print_settings()
                .is_some_and(|s| s.print_pages() == gtk::PrintPages::Selection)
            {
                made.retain(|(page, _)| pages.selected.contains(page));
            }
            let current = made
                .iter()
                .position(|(page, _)| Some(*page) == pages.current);
            if let Some(sheet) = current {
                operation.set_current_page(i32::try_from(sheet).unwrap_or(0));
            }
            operation.set_n_pages(i32::try_from(made.len()).unwrap_or(i32::MAX).max(1));
            *sheets_of.borrow_mut() = made;
        });
    }
    let painter = RefCell::new(painter);
    // Why a page could not be painted. The job ends there, and the window
    // says why, so that no blank page is printed in its place.
    let unpainted: Rc<RefCell<Option<String>>> = Rc::default();
    {
        let sheets_of = sheets_of.clone();
        let unpainted = unpainted.clone();
        operation.connect_draw_page(move |operation, context, index| {
            let sheets = sheets_of.borrow();
            let Some((_, sheet)) = usize::try_from(index).ok().and_then(|i| sheets.get(i)) else {
                return;
            };
            let mut painter = painter.borrow_mut();
            let painter = match painter.as_mut() {
                Ok(painter) => painter,
                Err(error) => {
                    unpainted.borrow_mut().get_or_insert(error.clone());
                    operation.cancel();
                    return;
                }
            };
            let cr = context.cairo_context();
            // The sheet fitted on the paper the printer has, which is the
            // size of the page unless the dialog chose another.
            let fit = (context.width() / f64::from(sheet.width.max(1.0)))
                .min(context.height() / f64::from(sheet.height.max(1.0)));
            cr.save().ok();
            if (fit - 1.0).abs() > 0.001 {
                // In the middle of the paper, with the space left over
                // shared on both sides.
                cr.translate(
                    (context.width() - f64::from(sheet.width) * fit) / 2.0,
                    (context.height() - f64::from(sheet.height) * fit) / 2.0,
                );
                cr.scale(fit, fit);
            }
            let painted = painter.paint(&cr, sheet);
            cr.restore().ok();
            if let Err(error) = painted {
                unpainted.borrow_mut().get_or_insert(error.to_string());
                operation.cancel();
            }
        });
    }
    operation.connect_done(move |operation, result| {
        let error = (result == gtk::PrintOperationResult::Error).then(|| {
            operation
                .error()
                .map_or_else(String::new, |e| e.to_string())
        });
        if let Some(error) = print_failure(error, unpainted.take()) {
            failed(error);
        }
    });
    operation
}

/// What a print job that ended has to tell: the error of the job itself,
/// or else why one of its pages could not be painted.
fn print_failure(job: Option<String>, unpainted: Option<String>) -> Option<String> {
    job.or(unpainted)
}

#[cfg(test)]
mod tests {
    use desk_model::Document;

    use super::*;
    use crate::text_nav::Spot;

    #[test]
    fn b199_a_page_that_cannot_be_painted_fails_the_print_job() {
        let page = || Some("cannot paint".to_owned());
        assert_eq!(print_failure(None, None), None);
        assert_eq!(print_failure(None, page()), page());
        // The error of the job itself comes first.
        let job = || Some("no printer".to_owned());
        assert_eq!(print_failure(job(), page()), job());
    }

    /// The text of a PDF, by `pdftotext` of Poppler, which the CI has.
    fn text_of(pdf: &[u8]) -> String {
        let dir = std::env::temp_dir().join(format!("desk-ui-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.pdf");
        std::fs::write(&path, pdf).unwrap();
        let out = std::process::Command::new("pdftotext")
            .arg(&path)
            .arg("-")
            .output()
            .expect("pdftotext is needed for this test (poppler-utils)");
        String::from_utf8(out.stdout).unwrap()
    }

    /// Runs a print job of `editor` to a file, and gives its text and what
    /// it told of an error.
    fn printed(
        editor: &TextEditor,
        pages: gtk::PrintPages,
        painter: Result<desk_render::Painter, String>,
    ) -> (String, Option<String>) {
        let told: Rc<RefCell<Option<String>>> = Rc::default();
        let error = told.clone();
        let chosen = Pages {
            current: Some(1),
            selected: vec![0, 2],
        };
        let job = print_job(editor, "Trip", chosen, painter, move |e| {
            error.replace(Some(e));
        });
        assert!(job.has_selection() && job.supports_selection());
        let settings = gtk::PrintSettings::new();
        settings.set_print_pages(pages);
        job.set_print_settings(Some(&settings));
        let path = std::env::temp_dir().join(format!("desk-ui-print-{}.pdf", std::process::id()));
        job.set_export_filename(&path);
        let _ = job.run(gtk::PrintOperationAction::Export, None::<&gtk::Window>);
        let pdf = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        let text = if pdf.is_empty() {
            String::new()
        } else {
            text_of(&pdf)
        };
        (text, told.take())
    }

    #[test]
    fn b219_a_print_job_has_the_pages_asked_for_or_says_why_not() {
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Typing", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Harbour\nLighthouse\nIsland")?;
                    let body = edit.document().body();
                    let [second, third] =
                        [1, 2].map(|n| desk_model::Position::new(body.get(n).unwrap().id(), 0));
                    let attrs = desk_model::ParaAttrs {
                        page_break_before: Some(true),
                        ..desk_model::ParaAttrs::default()
                    };
                    edit.set_paragraph_attrs(second, third, &attrs)
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let painter = || desk_render::Painter::new().map_err(|e| e.to_string());
            let words = |(text, error): (String, Option<String>)| {
                assert_eq!(error, None);
                text.split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            let all = words(printed(&editor, gtk::PrintPages::All, painter()));
            assert_eq!(all, ["Harbour", "Lighthouse", "Island"]);
            // The pages selected in the sidebar alone (EXP-03, PS-1982).
            let some = words(printed(&editor, gtk::PrintPages::Selection, painter()));
            assert_eq!(some, ["Harbour", "Island"]);
            // A page that cannot be painted ends the job, and says why.
            let (text, error) = printed(
                &editor,
                gtk::PrintPages::All,
                Err("cannot paint".to_owned()),
            );
            assert_eq!((text.trim(), error.as_deref()), ("", Some("cannot paint")));
        });
    }

    #[test]
    fn exp_05_a_pdf_takes_the_comments_only_when_asked() {
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Typing", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Hello world").map(|_| ())
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            editor
                .add_comment((Spot::new(0, 0), Spot::new(0, 5)), "Ana", "Check this")
                .unwrap();
            let without = text_of(&pdf_bytes(&editor, PdfOptions::default(), None).unwrap());
            assert!(without.contains("Hello world"));
            assert!(!without.contains("Check this"));
            let with = text_of(
                &pdf_bytes(
                    &editor,
                    PdfOptions {
                        comments: true,
                        ..PdfOptions::default()
                    },
                    None,
                )
                .unwrap(),
            );
            assert!(with.contains("Hello world"));
            assert!(with.contains("Check this"));
            assert!(with.contains("Ana"));
        });
    }

    #[test]
    fn exp_09_a_book_gets_its_pages_as_svg_and_its_fonts() {
        /// The pages, whether they are SVG, whether a font came, and the
        /// size of the pages.
        type Seen = (usize, bool, bool, (f64, f64));
        thread_local! {
            static SEEN: RefCell<Option<Seen>> =
                const { RefCell::new(None) };
        }
        fn write(
            document: &Document,
            settings: &crate::EpubSettings,
            pictures: &crate::EpubPictures,
        ) -> Result<Vec<u8>, String> {
            let svg = pictures
                .pages
                .iter()
                .all(|p| String::from_utf8_lossy(p).contains("<svg"));
            let family = document
                .styles()
                .printed_character(document.styles().default_paragraph())
                .font_family;
            let font = (pictures.font)(&family, 400, false).is_some();
            assert!(settings.fixed);
            SEEN.with(|s| {
                *s.borrow_mut() = Some((
                    pictures.pages.len(),
                    svg,
                    font,
                    pictures.page_sizes.first().copied().unwrap_or_default(),
                ));
            });
            assert!(pictures.modified.ends_with('Z'));
            Ok(b"epub".to_vec())
        }
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Typing", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Hello book").map(|_| ())
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            let settings = crate::EpubSettings {
                fixed: true,
                embed_fonts: true,
                ..crate::EpubSettings::default()
            };
            assert_eq!(epub_bytes(&editor, &settings, write).unwrap(), b"epub");
            let (pages, svg, font, size) = SEEN.with(|s| s.borrow_mut().take()).unwrap();
            assert_eq!(pages, 1);
            assert!(svg);
            // The default font, or the free one that stands for it, is a
            // file of its own.
            assert!(font);
            assert!(size.0 > 100.0 && size.1 > size.0);
        });
    }

    #[test]
    fn a_heading_has_the_author_and_the_full_date() {
        let (author, date) = heading("Ana", Some("2026-11-22T20:33:34"));
        assert_eq!(author, "Ana");
        assert!(date.contains("2026") && date.contains("20:33"));
        assert_eq!(
            super::heading("", None),
            ("Unknown author".to_owned(), String::new())
        );
    }

    #[test]
    fn a_pdf_is_named_with_its_extension() {
        let named = |p: &str| with_extension(PathBuf::from(p), "pdf");
        assert_eq!(named("/a/notes"), (PathBuf::from("/a/notes.pdf"), true));
        assert_eq!(
            named("/a/report.v2"),
            (PathBuf::from("/a/report.v2.pdf"), true)
        );
        assert_eq!(
            named("/a/report.PDF"),
            (PathBuf::from("/a/report.PDF"), false)
        );
    }

    #[test]
    fn w172_word_gets_pictures_of_objects_and_where_pages_start() {
        use desk_model::{Frame, Object, ObjectKind, Shape};
        thread_local! {
            static SEEN: RefCell<(usize, Option<Vec<u8>>)> = const { RefCell::new((0, None)) };
        }
        fn write(
            document: &desk_model::Document,
            pictures: &crate::ExportPictures,
            _password: Option<&str>,
        ) -> Result<Vec<u8>, String> {
            let shape = document.objects().iter().next().unwrap().id;
            SEEN.with(|s| {
                *s.borrow_mut() = (pictures.page_starts.len(), (pictures.picture)(shape))
            });
            Ok(b"docx".to_vec())
        }
        crate::with_gtk(|| {
            let mut document = Document::new_word_processing();
            document
                .transact("Shape", |edit| {
                    let start = edit.document().start();
                    edit.insert_text(start, "Text")?;
                    let object = Object::new(
                        edit.new_id(),
                        ObjectKind::Shape(Shape::Rectangle),
                        Frame::from_pt(100.0, 200.0, 50.0, 25.0),
                    );
                    edit.add_object(object)
                })
                .unwrap();
            let editor = TextEditor::new(&crate::view::DocumentView::new(), document);
            assert_eq!(docx_bytes(&editor, write, None).unwrap(), b"docx");
            let (pages, png) = SEEN.with(|s| s.borrow().clone());
            assert_eq!(pages, 1);
            // A PNG at twice the points of the shape.
            let png = png.unwrap();
            assert!(png.starts_with(b"\x89PNG"));
            let surface =
                gtk::cairo::ImageSurface::create_from_png(&mut std::io::Cursor::new(&png)).unwrap();
            assert_eq!((surface.width(), surface.height()), (100, 50));
        });
    }

    #[test]
    fn an_export_is_named_with_its_extension() {
        let named = |p: &str| with_extension(PathBuf::from(p), "docx");
        assert_eq!(named("/a/notes"), (PathBuf::from("/a/notes.docx"), true));
        assert_eq!(
            named("/a/notes.DOCX"),
            (PathBuf::from("/a/notes.DOCX"), false)
        );
    }
}

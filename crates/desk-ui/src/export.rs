// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Export to PDF and Word and print, from the window (W031, W034, W172,
//! W173).
//!
//! Pages 15.4 exports from one dialog, File > Export To, with a tab for
//! each format; the PDF tab takes the Image Quality, Include comments and
//! a password. Desk asks the same in a dialog of its own before the Save
//! dialog of GNOME. Print uses the print dialog of GNOME, with a tab of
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
    const ALL: [Self; 3] = [Self::Good, Self::Better, Self::Best];

    /// Its name in the menu.
    fn label(self) -> String {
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

/// What the PDF export was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PdfOptions {
    /// The quality of the pictures.
    pub quality: ImageQuality,
    /// Whether the comments go beside the pages.
    pub comments: bool,
}

/// The sheets of a document as they print, with `options`.
pub fn sheets(
    editor: &TextEditor,
    options: desk_render::PrintOptions,
) -> Vec<desk_render::DisplayList> {
    let local = crate::comments_page::author();
    let printed = editor.printed(&local, heading);
    let layout = editor.printed_layout();
    let mut system = desk_text::TextSystem::new();
    desk_render::sheets(&layout, &printed, options, &mut system)
}

/// Who wrote a comment and when, as the column beside the printed pages
/// writes it: the full date, as a printed page outlives the day.
fn heading(author: &str, date: Option<&str>) -> String {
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
    match when {
        Some(when) => tr("{author}, {date}")
            .replace("{author}", &author)
            .replace("{date}", &when),
        None => author,
    }
}

/// The PDF of a document, as bytes.
pub fn pdf_bytes(editor: &TextEditor, options: PdfOptions) -> Result<Vec<u8>, String> {
    let sheets = sheets(
        editor,
        desk_render::PrintOptions {
            comments: options.comments,
            ..desk_render::PrintOptions::default()
        },
    );
    let mut painter = desk_render::Painter::new().map_err(|e| e.to_string())?;
    painter.set_image_resolution(options.quality.pixels_per_point());
    painter
        .pdf_bytes(&sheets, editor.document().metadata())
        .map_err(|e| e.to_string())
}

/// Asks how to export a PDF, then where, and calls `chosen` with both.
/// The comments are offered only when the document has some.
pub fn ask_pdf(
    window: &gtk::Window,
    has_comments: bool,
    folder: Option<&Path>,
    stem: &str,
    chosen: impl Fn(PdfOptions, PathBuf) + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(&tr("Export to PDF")), None);
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let qualities = gtk::StringList::new(&[]);
    for quality in ImageQuality::ALL {
        qualities.append(&quality.label());
    }
    let quality = adw::ComboRow::builder()
        .title(tr("_Image Quality"))
        .use_underline(true)
        .model(&qualities)
        .selected(2)
        .build();
    list.append(&quality);
    let comments = adw::SwitchRow::builder()
        .title(tr("Include _Comments"))
        .use_underline(true)
        .sensitive(has_comments)
        .build();
    list.append(&comments);
    dialog.set_extra_child(Some(&list));
    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.add_response("export", &tr("_Export…"));
    dialog.set_response_appearance("export", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("export"));
    dialog.set_close_response("cancel");
    let window_for_save = window.clone();
    let folder = folder.map(Path::to_owned);
    let stem = stem.to_owned();
    let chosen = Rc::new(chosen);
    dialog.connect_response(None, move |_, response| {
        if response != "export" {
            return;
        }
        let options = PdfOptions {
            quality: ImageQuality::ALL
                .get(quality.selected() as usize)
                .copied()
                .unwrap_or_default(),
            comments: comments.is_active(),
        };
        let chosen = chosen.clone();
        ask_file(
            &window_for_save,
            PDF,
            folder.as_deref(),
            &stem,
            move |path| {
                chosen(options, path);
            },
        );
    });
    dialog.present(Some(window));
}

/// A format that a document is exported to: what the Save dialog names
/// and filters.
#[derive(Clone, Copy)]
pub struct FileKind {
    /// The extension of its files, without the dot.
    pub extension: &'static str,
    /// Its media type.
    pub media_type: &'static str,
}

/// PDF.
pub const PDF: FileKind = FileKind {
    extension: "pdf",
    media_type: "application/pdf",
};

/// Word (W172).
pub const WORD: FileKind = FileKind {
    extension: "docx",
    media_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
};

impl FileKind {
    /// The name of its files in the filter of the Save dialog.
    fn filter_name(self) -> String {
        match self.extension {
            "pdf" => tr("PDF document"),
            _ => tr("Word document"),
        }
    }

    /// The title of the Save dialog.
    fn title(self) -> String {
        match self.extension {
            "pdf" => tr("Export to PDF"),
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
pub fn docx_bytes(editor: &TextEditor, write: crate::WordFn) -> Result<Vec<u8>, String> {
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
    write(
        &document,
        &crate::ExportPictures {
            picture: &picture,
            page_starts: &starts,
            page_numbers: &page_numbers,
        },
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
fn object_png(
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

/// Prints the document with the print dialog of GNOME: the paper of the
/// document, every page or a range, and in a tab of its own whether the
/// comments and the backgrounds of the pages print. `failed` is told
/// what went wrong, when printing fails.
pub fn print(
    window: &gtk::Window,
    editor: &TextEditor,
    name: &str,
    failed: impl Fn(String) + 'static,
) {
    let operation = gtk::PrintOperation::new();
    operation.set_job_name(name);
    operation.set_unit(gtk::Unit::Points);
    operation.set_use_full_page(true);
    operation.set_embed_page_setup(true);
    let layout = editor.printed_layout();
    let (width, height) = (layout.setup.width.to_pt(), layout.setup.height.to_pt());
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
        operation.connect_create_custom_widget(move |_| {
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
            Some(column.upcast())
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
    let sheets_of: Rc<RefCell<Vec<desk_render::DisplayList>>> = Rc::default();
    {
        let editor = editor.clone();
        let sheets_of = sheets_of.clone();
        let options = options.clone();
        operation.connect_begin_print(move |operation, _| {
            // With the comments, a page whose column goes on is followed
            // by sheets of its own, which the range of the dialog counts
            // as pages too.
            let made = sheets(&editor, options.get());
            operation.set_n_pages(i32::try_from(made.len()).unwrap_or(i32::MAX).max(1));
            *sheets_of.borrow_mut() = made;
        });
    }
    let painter = Rc::new(RefCell::new(desk_render::Painter::new().ok()));
    {
        let sheets_of = sheets_of.clone();
        operation.connect_draw_page(move |_, context, index| {
            let sheets = sheets_of.borrow();
            let mut painter = painter.borrow_mut();
            let (Some(sheet), Some(painter)) = (
                usize::try_from(index).ok().and_then(|i| sheets.get(i)),
                painter.as_mut(),
            ) else {
                return;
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
            let _ = painter.paint(&cr, sheet);
            cr.restore().ok();
        });
    }
    // The window stays usable while the job is made and sent.
    operation.set_allow_async(true);
    operation.connect_done(move |operation, result| {
        if result == gtk::PrintOperationResult::Error {
            let error = operation
                .error()
                .map_or_else(String::new, |e| e.to_string());
            failed(error);
        }
    });
    if let Err(error) = operation.run(gtk::PrintOperationAction::PrintDialog, Some(window)) {
        // Told through `done` as well, when it ran.
        glib::g_warning!("desk", "printing failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use desk_model::Document;

    use super::*;
    use crate::text_nav::Spot;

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
            let without = text_of(&pdf_bytes(&editor, PdfOptions::default()).unwrap());
            assert!(without.contains("Hello world"));
            assert!(!without.contains("Check this"));
            let with = text_of(
                &pdf_bytes(
                    &editor,
                    PdfOptions {
                        comments: true,
                        ..PdfOptions::default()
                    },
                )
                .unwrap(),
            );
            assert!(with.contains("Hello world"));
            assert!(with.contains("Check this"));
            assert!(with.contains("Ana"));
        });
    }

    #[test]
    fn a_heading_has_the_author_and_the_full_date() {
        let heading = heading("Ana", Some("2026-11-22T20:33:34"));
        assert!(heading.starts_with("Ana, "));
        assert!(heading.contains("2026") && heading.contains("20:33"));
        assert_eq!(super::heading("", None), "Unknown author");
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
            assert_eq!(docx_bytes(&editor, write).unwrap(), b"docx");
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

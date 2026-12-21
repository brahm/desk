// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Desk Writer, the word processing and page layout app of Desk.
//!
//! Desk Writer aims at feature parity and document compatibility with Pages
//! '09, and saves documents as ODF text documents.

mod warnings;

use std::path::Path;

use desk_ui::commands::{Command, Needs, Section, When};
use desk_ui::gtk::glib;
use desk_ui::i18n::{n_, tr};
use desk_ui::{
    AppInfo, CellsMenu, ContainerKind, Document, ExportPictures, Fragment, Level, Object,
    ObjectsFormat, OpenError, Opened, Opener, Profile, Protection, Setting,
};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Writer",
    name: "Desk Writer",
    version: env!("CARGO_PKG_VERSION"),
};

/// What the shared window reads to be the window of Desk Writer.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Pages,
    files: Some(&OPENER),
    guide: true,
    // ⇧⌘H in Pages 15.4 (PXV-19).
    commands: &[Command::run(
        "win.insert-highlight",
        n_("Highlight the selection"),
        &["<Control><Shift>h"],
        Section::Container,
        Needs::Comments,
    )
    .when(When::Text)],
    levels: &[Level::Format, Level::Document],
    area: None,
    settings: &[
        Setting::NewDocuments,
        Setting::DefaultFont,
        Setting::WordCount,
        Setting::MoveObjectsAside,
        Setting::VerticalRuler,
        Setting::InvisiblesColor,
        Setting::ScreenView,
    ],
    cells: CellsMenu::TEXT,
};

/// The documents that Desk Writer opens.
const OPENER: Opener = Opener {
    filters: &[
        (n_("OpenDocument Text"), &["odt", "ott"]),
        (n_("Pages Documents"), &["pages", "template"]),
        (n_("Word Documents"), &["docx"]),
    ],
    open,
    saves: (n_("OpenDocument Text"), "odt"),
    save,
    objects: Some(ObjectsFormat {
        media_type: desk_filters::clip::OBJECTS_TYPE,
        write: copy_objects,
        read: paste_objects,
        text_type: desk_filters::clip::TEXT_TYPE,
        write_text: copy_text,
        read_text: paste_text,
        foreign_text_types: &desk_filters::clip::FOREIGN_TEXT_TYPES,
        read_foreign_text: paste_foreign_text,
        write_foreign_text: copy_foreign_text,
        named_styles: true,
    }),
    word: Some(word),
    epub: Some(epub),
    template: Some(desk_ui::TemplateFormat {
        name: n_("OpenDocument Text Template"),
        extension: "ott",
        media_type: desk_filters::TEMPLATE_MEDIA_TYPE,
        save: save_template,
        thumbnail: desk_filters::thumbnail_at,
    }),
};

/// Writes a document as an OpenDocument text template (W023, DOC-13),
/// encrypted with its password when it has one (W026).
fn save_template(
    document: &Document,
    thumbnail: Option<&[u8]>,
    protection: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    let Some(protection) = protection else {
        return desk_filters::write_ott_with_thumbnail(document, thumbnail)
            .map_err(|e| e.to_string());
    };
    let bytes =
        desk_filters::write_ott_with_thumbnail(document, None).map_err(|e| e.to_string())?;
    let hint = Some(protection.hint.trim()).filter(|h| !h.is_empty());
    desk_filters::encrypt_package(&bytes, &protection.password, hint).map_err(|e| e.to_string())
}

/// Writes a document as an EPUB book (W032, W174).
fn epub(
    document: &Document,
    settings: &desk_ui::EpubSettings,
    pictures: &desk_ui::EpubPictures,
) -> Result<Vec<u8>, String> {
    use desk_filters::{EpubCover, EpubLayout};
    let options = desk_filters::EpubOptions {
        title: settings.title.clone(),
        author: settings.author.clone(),
        cover: match (&settings.cover, settings.first_page_cover) {
            (_, true) => EpubCover::FirstPage,
            (Some(image), false) => EpubCover::Image(image.clone()),
            (None, false) => EpubCover::None,
        },
        layout: if settings.fixed {
            EpubLayout::Fixed
        } else {
            EpubLayout::Reflowable
        },
        category: settings.category.clone(),
        language: settings.language.clone(),
        use_toc: settings.use_toc,
        embed_fonts: settings.embed_fonts,
    };
    desk_filters::write_epub(
        document,
        &options,
        &desk_filters::EpubExtras {
            picture: pictures.pictures.picture,
            page_starts: pictures.pictures.page_starts,
            text_start: pictures.text_start,
            pages: pictures.pages,
            page_sizes: pictures.page_sizes,
            font: pictures.font,
            modified: pictures.modified,
        },
    )
    .map_err(|e| e.to_string())
}

/// Writes a document as a Word document (W172), with a password to open
/// it when one is given (EXP-08).
fn word(
    document: &Document,
    pictures: &ExportPictures,
    password: Option<&str>,
) -> Result<Vec<u8>, String> {
    let package = desk_filters::write_docx(
        document,
        &desk_filters::DocxExtras {
            picture: pictures.picture,
            page_starts: pictures.page_starts,
            page_numbers: pictures.page_numbers,
        },
    )
    .map_err(|e| e.to_string())?;
    match password {
        Some(password) => desk_filters::encrypt_docx(&package, password).map_err(|e| e.to_string()),
        None => Ok(package),
    }
}

/// Puts objects on the clipboard for the other apps of Desk.
fn copy_objects(document: &Document, objects: &[Object]) -> Result<Vec<u8>, String> {
    desk_filters::clip::write_objects(document, objects).map_err(|e| e.to_string())
}

/// Reads the objects that an app of Desk put on the clipboard.
fn paste_objects(bytes: &[u8]) -> Result<Document, String> {
    desk_filters::clip::read_objects(bytes)
        .map(|clip| clip.document().clone())
        .map_err(|e| e.to_string())
}

/// Puts text with its styles on the clipboard for the other apps of Desk.
fn copy_text(fragment: &Fragment) -> Result<Vec<u8>, String> {
    desk_filters::clip::write_text(fragment).map_err(|e| e.to_string())
}

/// Reads the text with its styles that an app of Desk put on the
/// clipboard.
fn paste_text(bytes: &[u8]) -> Result<Fragment, String> {
    desk_filters::clip::read_text(bytes).map_err(|e| e.to_string())
}

/// Reads formatted text that another program put on the clipboard.
fn paste_foreign_text(media_type: &str, bytes: &[u8]) -> Result<Fragment, String> {
    desk_filters::clip::read_foreign_text(media_type, bytes).map_err(|e| e.to_string())
}

/// Puts text with its formatting on the clipboard for other programs.
fn copy_foreign_text(fragment: &Fragment) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    desk_filters::clip::write_foreign_text(fragment).map_err(|e| e.to_string())
}

/// Writes a document as an OpenDocument text, with its preview, or
/// encrypted with its password and no preview (W026).
fn save(
    document: &Document,
    thumbnail: Option<&[u8]>,
    protection: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    let Some(protection) = protection else {
        return desk_filters::write_odt_with_thumbnail(document, thumbnail)
            .map_err(|e| e.to_string());
    };
    let bytes = desk_filters::write_odt(document).map_err(|e| e.to_string())?;
    let hint = Some(protection.hint.trim()).filter(|h| !h.is_empty());
    desk_filters::encrypt_package(&bytes, &protection.password, hint).map_err(|e| e.to_string())
}

/// The bytes of an OpenDocument text in the clear, decrypted with the
/// password when it has one (W026, DOC-08).
fn clear_odt(bytes: Vec<u8>, password: Option<&str>) -> Result<Vec<u8>, OpenError> {
    if !desk_filters::is_encrypted(&bytes) {
        return Ok(bytes);
    }
    let hint = desk_filters::password_hint(&bytes);
    let Some(password) = password else {
        return Err(OpenError::Password { hint, wrong: false });
    };
    match desk_filters::decrypt_package(&bytes, password) {
        Ok(clear) => Ok(clear),
        Err(desk_filters::OdfError::WrongPassword) => {
            Err(OpenError::Password { hint, wrong: true })
        }
        Err(error) => Err(OpenError::Failed(error.to_string())),
    }
}

/// Reads an OpenDocument text or a Pages '09 document.
fn open(path: &Path, password: Option<&str>) -> Result<Opened, OpenError> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("odt" | "ott") => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            // A template opens as a new document (DOC-13), whatever its
            // name ends in.
            let template = desk_filters::is_template(&bytes);
            let bytes = clear_odt(bytes, password)?;
            let (document, log) =
                desk_filters::read_odt_logged(&bytes).map_err(|e| e.to_string())?;
            Ok(Opened {
                document,
                warnings: log.entries().iter().map(warnings::describe).collect(),
                template,
            })
        }
        Some(extension @ ("pages" | "template")) => {
            let (document, log) =
                desk_filters::read_pages_at_logged(path).map_err(|e| e.to_string())?;
            Ok(Opened {
                document,
                warnings: log.entries().iter().map(warnings::describe).collect(),
                // A template of Pages '09.
                template: extension == "template",
            })
        }
        // Word documents (W170).
        Some("docx") => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let (document, log) =
                desk_filters::read_docx_logged(&bytes).map_err(|e| e.to_string())?;
            Ok(Opened {
                document,
                warnings: log.entries().iter().map(warnings::describe).collect(),
                template: false,
            })
        }
        _ => Err(OpenError::Failed(tr(
            "Desk Writer opens OpenDocument texts (.odt), Pages documents (.pages) and Word documents (.docx).",
        ))),
    }
}

fn main() -> glib::ExitCode {
    desk_ui::run(&PROFILE)
}

#[cfg(test)]
mod tests {
    use desk_ui::OpenError;
    use desk_ui::gtk::gio;

    #[test]
    fn doc_03_opens_the_documents_of_the_fixtures() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/fixtures/pages");
        let opened = super::open(&dir.join("lossy-import.pages"), None).unwrap();
        // What it opens, it saves as ODT, which opens again.
        let bytes = super::save(&opened.document, None, None).unwrap();
        let saved = desk_filters::read_odt(&bytes).unwrap();
        assert_eq!(saved.statistics().words, opened.document.statistics().words);
        // Everything in it is read now; the tracked changes of another
        // fixture are still left out, and the window says so.
        assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
        let lossy = super::open(&dir.join("rev-01-04-tracked-changes.pages"), None).unwrap();
        assert!(!lossy.warnings.is_empty());
        assert!(lossy.warnings[0].starts_with("Left out"));
        assert!(super::open(&dir.join("manifest.tsv"), None).is_err());
    }

    #[test]
    fn doc_23_opens_word_documents() {
        let mut document = desk_ui::Document::new_word_processing();
        document
            .transact("Text", |edit| {
                let start = edit.document().start();
                edit.insert_text(start, "Olá, Word")
            })
            .unwrap();
        let bytes = desk_filters::write_docx(&document, &Default::default()).unwrap();
        let dir = std::env::temp_dir().join(format!("desk-w170-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Carta.DOCX");
        std::fs::write(&path, bytes).unwrap();
        let opened = super::open(&path, None).unwrap();
        assert_eq!(opened.document.body().get(0).unwrap().text(), "Olá, Word");
        assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
        // A file that is not a Word document says so.
        std::fs::write(&path, b"not a package").unwrap();
        assert!(super::open(&path, None).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn doc_08_saves_and_opens_with_a_password() {
        let mut document = desk_ui::Document::new_word_processing();
        document
            .transact("Text", |edit| {
                let start = edit.document().start();
                edit.insert_text(start, "Segredo")
            })
            .unwrap();
        let protection = desk_ui::Protection {
            password: "pão".into(),
            hint: "  o café da manhã ".into(),
        };
        let bytes = super::save(&document, Some(b"not shown"), Some(&protection)).unwrap();
        // No preview shows the first page, and the hint is in the clear.
        assert!(desk_filters::is_encrypted(&bytes));
        assert_eq!(
            desk_filters::password_hint(&bytes).as_deref(),
            Some("o café da manhã")
        );
        let dir = std::env::temp_dir().join(format!("desk-w026-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Segredo.odt");
        std::fs::write(&path, bytes).unwrap();
        let hint = Some("o café da manhã".to_owned());
        assert_eq!(
            super::open(&path, None).err(),
            Some(OpenError::Password {
                hint: hint.clone(),
                wrong: false
            })
        );
        assert_eq!(
            super::open(&path, Some("pao")).err(),
            Some(OpenError::Password { hint, wrong: true })
        );
        let opened = super::open(&path, Some("pão")).unwrap();
        assert_eq!(opened.document.body().get(0).unwrap().text(), "Segredo");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn doc_13_a_template_opens_as_a_new_document() {
        let mut document = desk_ui::Document::new_word_processing();
        document
            .transact("Text", |edit| {
                let start = edit.document().start();
                edit.insert_text(start, "Prezado cliente,")
            })
            .unwrap();
        let dir = std::env::temp_dir().join(format!("desk-w023-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let template = super::save_template(&document, None, None).unwrap();
        // By what it is, whatever its name ends in.
        for name in ["Carta.ott", "Carta.odt"] {
            let path = dir.join(name);
            std::fs::write(&path, &template).unwrap();
            let opened = super::open(&path, None).unwrap();
            assert!(opened.template, "{name}");
            assert_eq!(opened.document.statistics().words, 2);
        }
        let plain = dir.join("Documento.odt");
        std::fs::write(&plain, super::save(&document, None, None).unwrap()).unwrap();
        assert!(!super::open(&plain, None).unwrap().template);
        // A template of a document with a password keeps it.
        let protection = desk_ui::Protection {
            password: "pão".into(),
            hint: String::new(),
        };
        let protected = dir.join("Segredo.ott");
        std::fs::write(
            &protected,
            super::save_template(&document, None, Some(&protection)).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            super::open(&protected, None),
            Err(OpenError::Password { .. })
        ));
        assert!(super::open(&protected, Some("pão")).unwrap().template);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exp_08_a_word_export_takes_a_password() {
        let document = desk_ui::Document::new_word_processing();
        let pages = std::collections::HashMap::new();
        let pictures = desk_ui::ExportPictures {
            picture: &|_| None,
            page_starts: &[],
            page_numbers: &pages,
        };
        let plain = super::word(&document, &pictures, None).unwrap();
        assert!(plain.starts_with(b"PK"));
        // With a password, a compound file of the agile encryption.
        let protected = super::word(&document, &pictures, Some("pão")).unwrap();
        assert!(protected.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]));
    }

    #[test]
    fn app_id_is_valid() {
        assert!(gio::Application::id_is_valid(super::APP.id));
    }

    #[test]
    fn int_23_the_profile_has_a_guide_when_one_is_installed_under_its_id() {
        // F1 and Help open the guide that ci/update-help.sh installs under
        // the id of the app (INT-23, D-016, B-165 AC-1).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let script = std::fs::read_to_string(root.join("ci/update-help.sh")).unwrap();
        let installed = script.contains(&format!("app={}\n", super::APP.id));
        assert_eq!(super::PROFILE.guide, installed);
        assert!(root.join("help/C/index.page").is_file());
    }

    #[test]
    fn b168_ac5_the_register_of_the_app_has_one_command_for_each_key() {
        assert_eq!(
            desk_ui::commands::problems(&super::PROFILE),
            Vec::<String>::new()
        );
    }

    #[test]
    fn app_has_its_icons() {
        assert!(desk_ui::has_icon(super::APP.id));
        assert!(desk_ui::has_icon(&format!("{}-symbolic", super::APP.id)));
    }
}

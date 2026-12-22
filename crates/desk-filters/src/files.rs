// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The files Desk reads and writes, by the extension of their names: one
//! table for the three apps and `desk-convert` (B-198, SF-13).

use std::path::Path;

use desk_model::Document;
pub use desk_model::files::{OpenError, Opened, Protection};

/// A kind of file, by the extension of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// OpenDocument text, `.odt`.
    Odt,
    /// OpenDocument text template, `.ott`.
    Ott,
    /// OpenDocument spreadsheet, `.ods`.
    Ods,
    /// OpenDocument spreadsheet template, `.ots`.
    Ots,
    /// OpenDocument presentation, `.odp`.
    Odp,
    /// OpenDocument presentation template, `.otp`.
    Otp,
    /// Pages '09 document, `.pages`, a package folder or a flat file.
    Pages,
    /// Pages '09 template, `.template`.
    PagesTemplate,
    /// Word document, `.docx`.
    Docx,
}

impl Format {
    /// The format that the extension of `path` names, in any case.
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "odt" => Self::Odt,
            "ott" => Self::Ott,
            "ods" => Self::Ods,
            "ots" => Self::Ots,
            "odp" => Self::Odp,
            "otp" => Self::Otp,
            "pages" => Self::Pages,
            "template" => Self::PagesTemplate,
            "docx" => Self::Docx,
            _ => return None,
        })
    }
}

/// Reads the file at `path` as `format` says, with `password` when it
/// takes one. A sheet of another program without a name is called
/// `sheet` and a number, and the cells it uses `table` and a number.
pub fn read(
    path: &Path,
    format: Format,
    password: Option<&str>,
    (sheet, table): (&str, &str),
) -> Result<Opened, OpenError> {
    let failed = |e: &dyn std::fmt::Display| OpenError::Failed(e.to_string());
    let (document, log) = match format {
        Format::Pages | Format::PagesTemplate => {
            crate::read_pages_at_logged(path).map_err(|e| failed(&e))?
        }
        Format::Docx => {
            let bytes = std::fs::read(path).map_err(|e| failed(&e))?;
            crate::read_docx_logged(&bytes).map_err(|e| failed(&e))?
        }
        Format::Odt | Format::Ott | Format::Ods | Format::Ots | Format::Odp | Format::Otp => {
            let bytes = std::fs::read(path).map_err(|e| failed(&e))?;
            // A template opens as a new document (DOC-13), whatever its
            // name ends in.
            let template = crate::is_template(&bytes);
            let bytes = in_the_clear(bytes, password)?;
            let (document, log) = match format {
                Format::Ods | Format::Ots => crate::read_ods_logged(&bytes, sheet, table),
                Format::Odp | Format::Otp => crate::read_odp_logged(&bytes),
                _ => crate::read_odt_logged(&bytes),
            }
            .map_err(|e| failed(&e))?;
            return Ok(Opened {
                document,
                log,
                template,
            });
        }
    };
    Ok(Opened {
        document,
        log,
        template: format == Format::PagesTemplate,
    })
}

/// The bytes of an ODF package in the clear, decrypted with the password
/// when it has one (W026, DOC-08).
fn in_the_clear(bytes: Vec<u8>, password: Option<&str>) -> Result<Vec<u8>, OpenError> {
    if !crate::is_encrypted(&bytes) {
        return Ok(bytes);
    }
    let hint = crate::password_hint(&bytes);
    let Some(password) = password else {
        return Err(OpenError::Password { hint, wrong: false });
    };
    match crate::decrypt_package(&bytes, password) {
        Ok(clear) => Ok(clear),
        Err(crate::OdfError::WrongPassword) => Err(OpenError::Password { hint, wrong: true }),
        Err(error) => Err(OpenError::Failed(error.to_string())),
    }
}

/// Writes a document as a file of `format`, with a preview of its first
/// page, a PNG image, unless a password encrypts it (W026). Pages and
/// Word files are not written here.
pub fn write(
    document: &Document,
    format: Format,
    thumbnail: Option<&[u8]>,
    password: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    // A file holds the kind of document its format names, so that the app
    // of that kind opens it.
    let kind = |sheets: bool, slides: bool| {
        document.is_spreadsheet() == sheets && document.is_presentation() == slides
    };
    let fits = match format {
        Format::Ods | Format::Ots => kind(true, false),
        Format::Odp | Format::Otp => kind(false, true),
        _ => kind(false, false),
    };
    if !fits {
        return Err(format!("this document is not written as {format:?}"));
    }
    // An encrypted file keeps no preview, which would show what it hides.
    let thumbnail = thumbnail.filter(|_| password.is_none());
    let bytes = match format {
        Format::Odt => crate::write_odt_with_thumbnail(document, thumbnail),
        Format::Ott => crate::write_ott_with_thumbnail(document, thumbnail),
        Format::Ods => crate::write_ods_with_thumbnail(document, thumbnail),
        Format::Ots => crate::write_ots_with_thumbnail(document, thumbnail),
        Format::Odp => crate::write_odp_with_thumbnail(document, thumbnail),
        Format::Otp => crate::write_otp_with_thumbnail(document, thumbnail),
        Format::Pages | Format::PagesTemplate | Format::Docx => {
            return Err(format!("{format:?} files are not written here"));
        }
    }
    .map_err(|e| e.to_string())?;
    let Some(password) = password else {
        return Ok(bytes);
    };
    let hint = Some(password.hint.trim()).filter(|h| !h.is_empty());
    crate::encrypt_package(&bytes, &password.password, hint).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sf13_ac11_formats_come_from_the_extension_in_any_case() {
        assert_eq!(Format::of(Path::new("a.ODS")), Some(Format::Ods));
        assert_eq!(Format::of(Path::new("dir.odt/a.otp")), Some(Format::Otp));
        assert_eq!(
            Format::of(Path::new("a.template")),
            Some(Format::PagesTemplate)
        );
        assert_eq!(Format::of(Path::new("a.numbers")), None);
        assert_eq!(Format::of(Path::new("odt")), None);
    }

    #[test]
    fn sf13_ac6_a_document_is_written_only_in_the_formats_of_its_kind() {
        let text = Document::new_word_processing();
        let sheets = Document::new_spreadsheet("Sheet", "Table");
        let slides = Document::new_presentation();
        for (document, kind) in [
            (&text, [Format::Odt, Format::Ott]),
            (&sheets, [Format::Ods, Format::Ots]),
            (&slides, [Format::Odp, Format::Otp]),
        ] {
            for format in [
                Format::Odt,
                Format::Ott,
                Format::Ods,
                Format::Ots,
                Format::Odp,
                Format::Otp,
            ] {
                assert_eq!(
                    write(document, format, None, None).is_ok(),
                    kind.contains(&format),
                    "{format:?}"
                );
            }
        }
    }

    #[test]
    fn sf13_ac7_a_password_is_asked_for_and_checked() {
        let dir = std::env::temp_dir().join(format!("desk-sf13-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Plan.ods");
        let document = Document::new_spreadsheet("Sheet", "Table");
        let protection = Protection {
            password: "secret".into(),
            hint: "the usual".into(),
        };
        std::fs::write(
            &path,
            write(&document, Format::Ods, Some(b"png"), Some(&protection)).unwrap(),
        )
        .unwrap();
        let names = ("Sheet", "Table");
        let asked = read(&path, Format::Ods, None, names).err().unwrap();
        assert_eq!(
            asked,
            OpenError::Password {
                hint: Some("the usual".into()),
                wrong: false
            }
        );
        let wrong = read(&path, Format::Ods, Some("guess"), names)
            .err()
            .unwrap();
        assert!(matches!(wrong, OpenError::Password { wrong: true, .. }));
        let opened = read(&path, Format::Ods, Some("secret"), names).unwrap();
        assert!(opened.document.is_spreadsheet());
        assert!(!opened.template);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

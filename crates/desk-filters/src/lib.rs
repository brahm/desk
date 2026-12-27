// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Import and export filters.
//!
//! Maps the Desk document model to and from ODF, through `desk-odf`, and
//! from iWork '09 documents, through `desk-iwork`. It also reads and
//! writes Word, Excel, CSV, PowerPoint, RTF and plain text files, and
//! exports ePub.
//!
//! So far it reads and writes ODF text documents, in the [`odt`] module,
//! and reads the text of Pages documents, in the [`pages`] module.

mod cells;
mod charts;
pub mod clip;
mod css;
pub mod docx;
pub mod docx_read;
pub mod epub;
mod error;
pub mod files;
pub mod html;
mod iwork;
mod merge;
mod numbers;
pub mod odt;
mod office;
pub mod pages;
mod paths;
pub mod picture;
mod sections;

/// What an import left out, which the model keeps for the Warnings window
/// (INT-22).
pub use desk_model::import_log as log;
/// The password to open an ODF package (W026, DOC-08).
pub use desk_odf::{
    OdfError, PASSWORD_HINT, decrypt_package, encrypt_package, is_encrypted, password_hint,
};
/// Templates of ODF, which open as new documents, and the preview of
/// the first page that a package keeps (DOC-13).
pub use desk_odf::{
    PRESENTATION_TEMPLATE_TYPE, SPREADSHEET_TEMPLATE_TYPE, TEMPLATE_MEDIA_TYPE, is_template,
    thumbnail, thumbnail_at,
};
/// The password to open of a Word document (W172, EXP-08).
pub use desk_ooxml::encrypt_docx;
pub use docx::{DocxExtras, write_docx};
pub use docx_read::{read_docx, read_docx_logged};
pub use epub::{EpubCover, EpubExtras, EpubLayout, EpubOptions, write_epub};
pub use error::FilterError;
pub use log::ImportLog;
pub use merge::merge_tables;
pub use odt::{
    read_odp, read_odp_logged, read_ods, read_ods_logged, read_odt, read_odt_logged,
    write_odp_with_thumbnail, write_ods_with_thumbnail, write_odt, write_odt_with_thumbnail,
    write_otp_with_thumbnail, write_ots_with_thumbnail, write_ott_with_thumbnail,
};
pub use pages::{read_pages, read_pages_at, read_pages_at_logged, read_pages_logged};

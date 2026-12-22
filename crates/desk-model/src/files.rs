// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What opening a file gives the apps, and what saving one takes, the same
//! whatever the format (SF-13).

use crate::Document;
use crate::import_log::ImportLog;

/// A document that an app read, and what the reading left out.
pub struct Opened {
    /// The document.
    pub document: Document,
    /// What the import could not bring in, for the Warnings window
    /// (INT-22).
    pub log: ImportLog,
    /// Whether the file is a template, which opens as a new document with
    /// no file, as Pages opens one (DOC-13).
    pub template: bool,
}

/// Why a document did not open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// It could not be read, for the reason given.
    Failed(String),
    /// It takes a password to open, which was not given or was wrong
    /// (W026, DOC-08).
    Password {
        /// The hint of the password, when the document has one.
        hint: Option<String>,
        /// Whether a password was given and it was wrong.
        wrong: bool,
    },
}

impl From<String> for OpenError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

/// The password to open a document, with its hint (W026, DOC-08).
#[derive(Clone, PartialEq, Eq)]
pub struct Protection {
    /// The password.
    pub password: String,
    /// The hint shown when the password is asked for; empty for none.
    pub hint: String,
}

impl std::fmt::Debug for Protection {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        // The password stays out of logs and panics.
        f.debug_struct("Protection")
            .field("hint", &self.hint)
            .finish_non_exhaustive()
    }
}

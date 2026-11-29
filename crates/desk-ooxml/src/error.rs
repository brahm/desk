// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Errors of the reader and the writer.

use std::fmt;

/// Why a package could not be read or written.
#[derive(Debug)]
#[non_exhaustive]
pub enum OoxmlError {
    /// The zip container could not be read or written.
    Zip(zip::result::ZipError),
    /// A part could not be read or written.
    Io(std::io::Error),
    /// A part is not well formed, or is too large or too deep to read.
    Malformed(String),
    /// The package has no document of WordprocessingML.
    NotWord,
}

impl fmt::Display for OoxmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zip(error) => write!(f, "the zip container is damaged: {error}"),
            Self::Io(error) => write!(f, "{error}"),
            Self::Malformed(what) => write!(f, "the document is damaged: {what}"),
            Self::NotWord => write!(f, "the file is not a Word document"),
        }
    }
}

impl std::error::Error for OoxmlError {}

impl From<zip::result::ZipError> for OoxmlError {
    fn from(error: zip::result::ZipError) -> Self {
        Self::Zip(error)
    }
}

impl From<std::io::Error> for OoxmlError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

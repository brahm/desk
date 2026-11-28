// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Errors of the writer.

use std::fmt;

/// Why a package could not be written.
#[derive(Debug)]
#[non_exhaustive]
pub enum OoxmlError {
    /// The zip container could not be written.
    Zip(zip::result::ZipError),
    /// A part could not be written.
    Io(std::io::Error),
}

impl fmt::Display for OoxmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zip(error) => write!(f, "the zip container could not be written: {error}"),
            Self::Io(error) => write!(f, "{error}"),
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

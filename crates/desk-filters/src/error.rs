// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Why a document could not be read or written.

use std::fmt;

use desk_model::ModelError;
use desk_odf as odf;

/// Why a document could not be read or written.
#[derive(Debug)]
pub enum FilterError {
    /// The ODF package could not be read or written.
    Odf(odf::OdfError),
    /// The iWork document could not be read.
    Iwork(desk_iwork::IworkError),
    /// The Word document could not be written.
    Ooxml(desk_ooxml::OoxmlError),
    /// The document could not be built.
    Model(ModelError),
    /// A package of another format, as an EPUB book, could not be
    /// written.
    Write(String),
}

impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Odf(error) => error.fmt(f),
            Self::Iwork(error) => error.fmt(f),
            Self::Ooxml(error) => error.fmt(f),
            Self::Model(error) => write!(f, "the document could not be built: {error:?}"),
            Self::Write(error) => write!(f, "the file could not be written: {error}"),
        }
    }
}

impl std::error::Error for FilterError {}

impl From<odf::OdfError> for FilterError {
    fn from(error: odf::OdfError) -> Self {
        Self::Odf(error)
    }
}

impl From<desk_iwork::IworkError> for FilterError {
    fn from(error: desk_iwork::IworkError) -> Self {
        Self::Iwork(error)
    }
}

impl From<desk_ooxml::OoxmlError> for FilterError {
    fn from(error: desk_ooxml::OoxmlError) -> Self {
        Self::Ooxml(error)
    }
}

impl From<ModelError> for FilterError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

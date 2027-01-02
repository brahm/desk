// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The floating objects of a document to and from ODF drawing objects
//! (OBJ-01, OBJ-08, OBJ-13, OBJ-17).
//!
//! An object fixed on a page is a drawing object anchored to that page,
//! measured from the corner of the paper; one that moves with a paragraph
//! is anchored to it, measured from the left of the text and the top of
//! the paragraph. An object in the text is anchored `as-char` where its
//! mark is, standing on the baseline.

mod captions;
mod drawings;
mod in_text;
mod looks;
mod pictures;
mod places;
mod read;
mod shapes;
mod write;

pub(super) use in_text::{import_story_inline_objects, inline_placeholder};
pub(crate) use looks::chart_picture;
pub(super) use looks::{
    FRAME, chart_look, fill_picture, fill_with_image, image_mode, model_gradient,
    odf_advanced_gradient, odf_gradient, percent_of_tile, tile, tile_size,
};
pub(super) use places::{import_pins, parse_moved_from, parse_pin};
pub(super) use read::{import_master_objects, import_objects};
pub(crate) use shapes::parametric_shape;
pub(super) use write::{Exporter, export_master_objects, export_objects};

pub(super) use crate::picture::OBJECT_MAX_SIDE as MAX_SIDE;

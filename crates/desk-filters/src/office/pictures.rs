// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pictures in the files of Office.

use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{Object, ObjectKind, PictureFormat};
use desk_ooxml as w;

/// The pictures of a file of Office that were put in the package of ODF,
/// by their place among its media.
#[derive(Default)]
pub(crate) struct Taken(HashMap<usize, String>);

impl Taken {
    /// The path in the package of ODF of a picture, which goes in the
    /// `pictures` of the package once; none when there is no such picture.
    pub(crate) fn path(
        &mut self,
        media: &[w::Media],
        index: usize,
        pictures: &mut Vec<(String, Arc<[u8]>)>,
    ) -> Option<String> {
        if let Some(path) = self.0.get(&index) {
            return Some(path.clone());
        }
        let media = media.get(index)?;
        let path = format!("Pictures/word{}.{}", index + 1, media.extension);
        pictures.push((path.clone(), Arc::clone(&media.data)));
        self.0.insert(index, path.clone());
        Some(path)
    }
}

/// Whether Desk draws a picture: those of Windows it does not.
pub(crate) fn is_drawn(media: &w::Media) -> bool {
    !matches!(media.extension, "emf" | "wmf" | "bin")
}

/// The place in the `media` of a file of a PNG or JPEG picture, put there
/// once.
pub(crate) fn put(media: &mut Vec<w::Media>, data: Arc<[u8]>, jpeg: bool) -> usize {
    let (extension, content_type) = if jpeg {
        ("jpeg", "image/jpeg")
    } else {
        ("png", "image/png")
    };
    if let Some(at) = media
        .iter()
        .position(|m| m.data == data && m.extension == extension)
    {
        return at;
    }
    media.push(w::Media {
        extension,
        content_type,
        data,
    });
    media.len() - 1
}

/// The picture of an object, and whether it is JPEG and not PNG: as it is
/// when Office can show it so, or as it is `drawn`.
pub(crate) fn of_object(
    object: &Object,
    drawn: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<(Arc<[u8]>, bool)> {
    let plain = object.picture.is_plain()
        && object.style.stroke.is_none()
        && object.style.shadow.is_none()
        && object.style.frame.is_none()
        && object.style.opacity == 100
        && object.rotation == 0
        && !object.flip_horizontal
        && !object.flip_vertical;
    let own = match &object.kind {
        ObjectKind::Image(picture) => match picture.format() {
            PictureFormat::Png => Some((picture.shared_data(), false)),
            PictureFormat::Jpeg => Some((picture.shared_data(), true)),
            _ => None,
        },
        _ => None,
    };
    if plain && own.is_some() {
        return own;
    }
    drawn().map(|png| (png.into(), false)).or(own)
}

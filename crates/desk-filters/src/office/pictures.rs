// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pictures in the files of Office.

use std::collections::HashMap;
use std::sync::Arc;

use desk_model::{Object, ObjectKind, Picture, PictureFormat};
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

/// The name of the file that a picture came from, as Office keeps it, at times
/// with its folders. A name with no extension is one that Office made up, such
/// as `Picture 1` (B-288).
pub(crate) fn file_name(name: &str) -> Option<String> {
    let name = name.rsplit('\\').next()?;
    let (stem, extension) = name.rsplit_once('.')?;
    let known =
        (2..=5).contains(&extension.len()) && extension.bytes().all(|b| b.is_ascii_alphanumeric());
    (known && !stem.trim().is_empty()).then(|| name.to_owned())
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

/// The data of a picture that Office shows as it is, and whether it is JPEG and
/// not PNG.
pub(crate) fn as_it_is(picture: &Picture) -> Option<(Arc<[u8]>, bool)> {
    match picture.format() {
        PictureFormat::Png => Some((picture.shared_data(), false)),
        PictureFormat::Jpeg => Some((picture.shared_data(), true)),
        _ => None,
    }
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
        ObjectKind::Image(picture) => as_it_is(picture),
        _ => None,
    };
    if plain && own.is_some() {
        return own;
    }
    drawn().map(|png| (png.into(), false)).or(own)
}

#[cfg(test)]
mod tests {
    /// W108, B-124 AC-61: the names of files are told from those that Word makes up
    /// (B-288).
    #[test]
    fn b_288_the_file_that_a_picture_came_from() {
        let name = |name: &str| super::file_name(name);
        assert_eq!(name("photo.JPG").as_deref(), Some("photo.JPG"));
        assert_eq!(name(r"C:\Users\Ana\a.b.png").as_deref(), Some("a.b.png"));
        for made_up in [
            "Picture 1",
            "Imagem 2",
            "Fig. 3",
            "",
            ".png",
            "a.",
            "v1.2 final",
        ] {
            assert_eq!(name(made_up), None, "{made_up}");
        }
    }
}

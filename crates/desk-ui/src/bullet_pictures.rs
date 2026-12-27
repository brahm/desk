// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The image bullets that come with Desk (LST-03): pictures drawn here,
//! so that they need no files, and pictures from files of the user.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

use desk_model::{Picture, Rgba};
use gtk::cairo;
use gtk::prelude::*;

use crate::i18n::{n_, tr};

/// The side of a picture that comes with Desk, in pixels.
const SIDE: i32 = 64;

/// How a picture that comes with Desk is drawn.
#[derive(Clone, Copy)]
enum Form {
    /// A ball with a light on it.
    Ball,
    /// A check mark on a square.
    Check,
    /// A circle with a hole in it.
    Ring,
    /// A circle with a white point in it.
    Dot,
    /// The corners of a polygon, from -1 to 1.
    Polygon(&'static [(f64, f64)]),
}

/// The corners of a star: ten, far and near in turn.
const STAR: [(f64, f64); 10] = [
    (0.0, -1.2),
    (0.294, -0.405),
    (1.141, -0.371),
    (0.476, 0.155),
    (0.705, 0.971),
    (0.0, 0.5),
    (-0.705, 0.971),
    (-0.476, 0.155),
    (-1.141, -0.371),
    (-0.294, -0.405),
];

/// The forms of the pictures, with the name of each.
const FORMS: [(&str, Form); 10] = [
    (n_("Ball"), Form::Ball),
    (n_("Check Mark"), Form::Check),
    (n_("Star"), Form::Polygon(&STAR)),
    (
        n_("Diamond"),
        Form::Polygon(&[(0.0, -1.2), (1.2, 0.0), (0.0, 1.2), (-1.2, 0.0)]),
    ),
    (
        n_("Triangle"),
        Form::Polygon(&[(-0.8, -1.0), (1.1, 0.0), (-0.8, 1.0)]),
    ),
    (
        n_("Arrow"),
        Form::Polygon(&[
            (-1.1, -0.4),
            (0.1, -0.4),
            (0.1, -1.0),
            (1.1, 0.0),
            (0.1, 1.0),
            (0.1, 0.4),
            (-1.1, 0.4),
        ]),
    ),
    (n_("Ring"), Form::Ring),
    (
        n_("Hexagon"),
        Form::Polygon(&[
            (1.0, 0.0),
            (0.5, 0.866),
            (-0.5, 0.866),
            (-1.0, 0.0),
            (-0.5, -0.866),
            (0.5, -0.866),
        ]),
    ),
    (
        n_("Cross"),
        Form::Polygon(&[
            (-0.35, -1.0),
            (0.35, -1.0),
            (0.35, -0.35),
            (1.0, -0.35),
            (1.0, 0.35),
            (0.35, 0.35),
            (0.35, 1.0),
            (-0.35, 1.0),
            (-0.35, 0.35),
            (-1.0, 0.35),
            (-1.0, -0.35),
            (-0.35, -0.35),
        ]),
    ),
    (n_("Dot"), Form::Dot),
];

/// The colors of the pictures, with the name of each.
const COLORS: [(&str, (f64, f64, f64)); 6] = [
    (n_("Blue"), (0.21, 0.52, 0.89)),
    (n_("Green"), (0.18, 0.76, 0.49)),
    (n_("Orange"), (0.9, 0.38, 0.0)),
    (n_("Purple"), (0.57, 0.25, 0.67)),
    (n_("Red"), (0.88, 0.11, 0.14)),
    (n_("Gray"), (0.37, 0.36, 0.39)),
];

/// How many colors each form comes in, which is a row of their grid.
pub const PER_ROW: usize = COLORS.len();

/// How many pictures come with Desk: each form in each color.
pub const READY: usize = FORMS.len() * PER_ROW;

/// The name of a picture that comes with Desk, as "Star, Red".
pub fn ready_name(index: usize) -> String {
    let (form, color) = (FORMS[index / PER_ROW].0, COLORS[index % PER_ROW].0);
    // Translators: the name of a small picture, such as "Star, Red".
    tr("{shape}, {color}")
        .replace("{shape}", &tr(form))
        .replace("{color}", &tr(color))
}

/// Draws a picture that comes with Desk in a square of `side`.
pub fn draw_ready(cr: &cairo::Context, index: usize, side: f64) -> Result<(), cairo::Error> {
    let (_, form) = FORMS[index / PER_ROW];
    let (_, (red, green, blue)) = COLORS[index % PER_ROW];
    cr.translate(side / 2.0, side / 2.0);
    // The farthest corner is 1.2 from the middle.
    cr.scale(side / 2.4, side / 2.4);
    cr.set_source_rgb(red, green, blue);
    match form {
        Form::Polygon(corners) => {
            for &(x, y) in corners {
                cr.line_to(x, y);
            }
            cr.fill()
        }
        Form::Check => {
            cr.rectangle(-1.0, -1.0, 2.0, 2.0);
            cr.fill()?;
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_line_width(0.3);
            for (x, y) in [(-0.5, 0.0), (-0.1, 0.45), (0.6, -0.5)] {
                cr.line_to(x, y);
            }
            cr.stroke()
        }
        Form::Ring => {
            cr.set_line_width(0.45);
            cr.arc(0.0, 0.0, 0.8, 0.0, 2.0 * PI);
            cr.stroke()
        }
        Form::Ball | Form::Dot => {
            cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
            cr.fill()?;
            let (at, light) = match form {
                Form::Ball => (-0.3, 0.45),
                _ => (0.0, 1.0),
            };
            cr.set_source_rgba(1.0, 1.0, 1.0, light);
            cr.arc(at, at, 0.35, 0.0, 2.0 * PI);
            cr.fill()
        }
    }
}

/// A picture that comes with Desk.
pub fn ready(index: usize) -> Option<Picture> {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, SIDE, SIDE).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        draw_ready(&cr, index, f64::from(SIDE)).ok()?;
    }
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Picture::from_png(png)
}

/// The picture that a new image bullet takes.
pub fn default_picture() -> Option<Picture> {
    ready(0)
}

/// The picture of an image file, in any format that GTK reads, as PNG.
pub fn picture_from_file(file: &gtk::gio::File) -> Option<Picture> {
    let texture = gtk::gdk::Texture::from_file(file).ok()?;
    Picture::from_png(texture.save_to_png_bytes().to_vec())
}

/// The picture of an image file for a document: PNG, JPEG, PDF, SVG and
/// HEIC as they are, so that photographs stay small and drawings stay
/// sharp, and any other format that GTK reads as PNG (OBJ-01, W108).
///
/// A file larger than `MAX_PICTURE` is not read, as one dropped on the
/// document was read whole whatever its size (review RV, batch 5).
pub fn document_picture_from_file(file: &gtk::gio::File) -> Option<Picture> {
    picture_of_bytes(load_bounded(file, MAX_PICTURE)?.into(), file)
}

/// What a file puts in a document.
pub enum FileContent {
    /// A 3D object (W116).
    Model(desk_model::Model3d),
    /// A movie or a sound.
    Media(desk_model::Media),
    /// An image.
    Picture(Picture),
}

/// The 3D object, the movie, the sound or the image of a file, which is
/// read once to find which of them it is (B-203).
pub fn content_from_file(file: &gtk::gio::File) -> Option<FileContent> {
    let bytes: Arc<[u8]> = load_bounded(file, MAX_PICTURE)?.into();
    if bytes.len() as u64 <= MAX_MEDIA {
        // A 3D model is a zip, which no movie or picture is (W116).
        if let Some(model) = model_of_bytes(&bytes, file) {
            return Some(FileContent::Model(model));
        }
        if let Some(media) = media_of_bytes(bytes.clone(), file) {
            return Some(FileContent::Media(media));
        }
    }
    picture_of_bytes(bytes, file).map(FileContent::Picture)
}

/// The name of a file, which the File row of the Inspector shows.
fn name_of(file: &gtk::gio::File) -> Option<Arc<str>> {
    desk_model::file_name(&file.basename()?.to_string_lossy())
}

/// The picture of the bytes of a file, with its name.
fn picture_of_bytes(bytes: Arc<[u8]>, file: &gtk::gio::File) -> Option<Picture> {
    let mut picture = read_picture(bytes)?;
    picture.name = name_of(file);
    Some(picture)
}

pub(crate) fn read_picture(shared: Arc<[u8]>) -> Option<Picture> {
    let bytes: &[u8] = &shared;
    if bytes.starts_with(b"%PDF-") {
        let (width, height) = desk_render::pdf_size(bytes)?;
        return Picture::from_pdf(shared, width, height);
    }
    if desk_model::is_svg(bytes) {
        // One that librsvg cannot measure is taken as GTK reads it.
        return desk_render::svg_size(bytes)
            .and_then(|(width, height)| Picture::from_svg(shared.clone(), width, height))
            .or_else(|| as_gtk_reads(&shared));
    }
    if desk_model::is_heif(bytes) {
        // Measured as it is drawn, with its turns; one that cannot be
        // decoded is taken as GTK reads it, if it can.
        let picture = desk_render::heic_size(bytes)
            .and_then(|(width, height)| Picture::from_heic(shared.clone(), width, height))
            .filter(|p| desk_render::picture_surface(p).is_some());
        return picture.or_else(|| as_gtk_reads(&shared));
    }
    Picture::from_bytes(shared.clone())
        // A JPEG that the renderer cannot decode is taken as GTK reads it.
        .filter(|p| desk_render::picture_surface(p).is_some())
        .or_else(|| as_gtk_reads(&shared))
}

/// The picture of an image in any format that GTK reads, as PNG.
fn as_gtk_reads(bytes: &Arc<[u8]>) -> Option<Picture> {
    let texture =
        gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(bytes.clone())).ok()?;
    Picture::from_png(texture.save_to_png_bytes().to_vec())
}

/// The largest movie or sound a document keeps, as large as a file of a
/// package that Desk reads.
const MAX_MEDIA: u64 = 64 << 20;

/// The largest picture file a document takes in.
const MAX_PICTURE: u64 = 256 << 20;

/// The size of a file, in bytes, when its file system knows it.
fn file_size(file: &gtk::gio::File) -> Option<u64> {
    let size = file
        .query_info(
            "standard::size",
            gtk::gio::FileQueryInfoFlags::NONE,
            gtk::gio::Cancellable::NONE,
        )
        .ok()?
        .size();
    u64::try_from(size).ok()
}

/// The bytes of a file of at most `most` bytes. One whose size is not
/// known, as on some remote places, is read up to the bound rather than
/// refused (second review of RV batch 5).
fn load_bounded(file: &gtk::gio::File, most: u64) -> Option<Vec<u8>> {
    if file_size(file).is_some_and(|size| size > most) {
        return None;
    }
    let stream = file.read(gtk::gio::Cancellable::NONE).ok()?;
    let mut out = Vec::new();
    loop {
        let chunk = stream
            .read_bytes(1 << 16, gtk::gio::Cancellable::NONE)
            .ok()?;
        if chunk.is_empty() {
            break;
        }
        if (out.len() + chunk.len()) as u64 > most {
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

/// A movie or a sound from a file, if Desk knows its format and it is
/// not too large to keep in a document (OBJ-18).
pub fn media_from_file(file: &gtk::gio::File) -> Option<desk_model::Media> {
    media_of_bytes(load_bounded(file, MAX_MEDIA)?.into(), file)
}

fn media_of_bytes(bytes: Arc<[u8]>, file: &gtk::gio::File) -> Option<desk_model::Media> {
    let mut media = desk_model::Media::from_bytes(bytes)?;
    media.name = name_of(file);
    Some(media)
}

/// The 3D model of a file, if it is one that Desk reads (W116), as
/// large as a movie may be.
///
/// A glTF comes with the files it names beside it, gathered into one GLB
/// that the document keeps, and an OBJ with its materials and pictures,
/// turned into a GLB (D-033): only files in its folder, or folders under
/// it, are read, and only those that its views, textures and materials
/// use; none for a GLB or a USDZ. `desk_model::import_model` refuses the
/// paths that leave the folder or name hidden files, and a link that
/// leads out of it is not followed.
pub fn model_from_file(file: &gtk::gio::File) -> Option<desk_model::Model3d> {
    model_of_bytes(&load_bounded(file, MAX_MEDIA)?, file)
}

fn model_of_bytes(bytes: &[u8], file: &gtk::gio::File) -> Option<desk_model::Model3d> {
    // The folder, as it really is, for the files beside the model; none
    // for a file that is not on a disk.
    let folder = file.parent().and_then(|folder| {
        let root = std::fs::canonicalize(folder.path()?).ok()?;
        Some((folder, root))
    });
    let mut budget = MAX_MEDIA.saturating_sub(bytes.len() as u64);
    let bytes = desk_model::import_model(bytes, &mut |path| {
        let (folder, root) = folder.as_ref()?;
        let real = std::fs::canonicalize(folder.resolve_relative_path(path).path()?).ok()?;
        // Inside the folder, and not hidden there, even through a link.
        let hidden = real.strip_prefix(root).ok().is_none_or(|below| {
            below
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        });
        if hidden || !real.is_file() {
            return None;
        }
        let data = load_bounded(&gtk::gio::File::for_path(&real), budget)?;
        budget = budget.saturating_sub(data.len() as u64);
        Some(data)
    })
    .ok()?;
    if bytes.len() as u64 > MAX_MEDIA {
        return None;
    }
    let mut model = desk_model::Model3d::from_bytes(bytes).filter(|m| m.scene().is_ok())?;
    model.name = name_of(file);
    Some(model)
}

/// Adds the 3D models that Desk reads to a filter.
fn add_models(filter: &gtk::FileFilter) {
    for format in desk_model::ModelFormat::ALL {
        filter.add_mime_type(format.media_type());
        filter.add_suffix(format.extension());
    }
    for format in desk_model::ModelImport::ALL {
        filter.add_mime_type(format.media_type());
        filter.add_suffix(format.extension());
    }
}

/// The filter of the 3D models that Desk reads (W116).
pub fn model_filter() -> gtk::FileFilter {
    let models = gtk::FileFilter::new();
    models.set_name(Some(&crate::i18n::tr("3D Objects")));
    add_models(&models);
    models
}

/// The filters of the dialogs that choose a picture for a document: the
/// images and PDF, with movies, sounds and 3D objects when `media`.
pub fn document_picture_filters(with_media: bool) -> gtk::gio::ListStore {
    let images = gtk::FileFilter::new();
    images.set_name(Some(&crate::i18n::tr("Images")));
    images.add_mime_type("image/*");
    images.add_mime_type("application/pdf");
    images.add_suffix("pdf");
    let media = gtk::FileFilter::new();
    media.set_name(Some(&crate::i18n::tr("Movies and Sounds")));
    for kind in ["video/*", "audio/*"] {
        media.add_mime_type(kind);
    }
    let all = gtk::FileFilter::new();
    all.set_name(Some(&crate::i18n::tr(
        "Images, Movies, Sounds and 3D Objects",
    )));
    all.add_mime_type("image/*");
    for kind in ["application/pdf", "video/*", "audio/*"] {
        all.add_mime_type(kind);
    }
    add_models(&all);
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    if with_media {
        filters.append(&all);
    }
    filters.append(&images);
    if with_media {
        filters.append(&media);
        filters.append(&model_filter());
    }
    filters
}

/// The image of a picture for GTK, for menus and the clipboard: PNG and
/// JPEG as they are, and the others, which GTK may not read, as their
/// pixels drawn in PNG (W108).
pub fn texture(picture: &Picture) -> Option<gtk::gdk::Texture> {
    use desk_model::PictureFormat;
    if matches!(picture.format(), PictureFormat::Png | PictureFormat::Jpeg) {
        return gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from(picture.data())).ok();
    }
    let surface = desk_render::picture_surface(picture)?;
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(png)).ok()
}

/// A small picture for a row of a list, `width` by `height` pixels, which
/// the middle of the picture fills; at twice the size, for a sharp screen.
pub fn thumbnail(picture: &Picture, width: i32, height: i32) -> Option<gtk::gdk::Texture> {
    let source = desk_render::picture_surface(picture)?;
    let small = cairo::ImageSurface::create(cairo::Format::ARgb32, width * 2, height * 2).ok()?;
    let (w, h) = (f64::from(width * 2), f64::from(height * 2));
    let (sw, sh) = (f64::from(source.width()), f64::from(source.height()));
    let scale = (w / sw).max(h / sh);
    {
        let cr = cairo::Context::new(&small).ok()?;
        cr.translate((w - sw * scale) / 2.0, (h - sh * scale) / 2.0);
        cr.scale(scale, scale);
        cr.set_source_surface(&source, 0.0, 0.0).ok()?;
        cr.source().set_filter(cairo::Filter::Good);
        cr.paint().ok()?;
    }
    let mut png = Vec::new();
    small.write_to_png(&mut png).ok()?;
    gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(png)).ok()
}

/// The color most seen in a picture, for a style made from an image (B-300).
pub fn main_color(picture: &Picture) -> Option<Rgba> {
    main_colors(picture, 1).pop()
}

/// The colors most seen in a picture, `most` of them that differ. A color
/// counts more than a gray, so that a photo on white paper gives its own.
pub fn main_colors(picture: &Picture, most: usize) -> Vec<Rgba> {
    let mut seen = colors_seen(picture).unwrap_or_default();
    seen.sort_unstable_by(|a, b| b.cmp(a));
    let mut colors: Vec<Rgba> = Vec::new();
    for (_, [red, green, blue, count]) in seen {
        let [red, green, blue] = [red, green, blue].map(|sum| (sum / count) as u8);
        let color = Rgba::rgb(red, green, blue);
        let near = |own: &Rgba| {
            let parts = [(own.r, red), (own.g, green), (own.b, blue)];
            parts.iter().all(|(a, b)| a.abs_diff(*b) < 48)
        };
        if colors.len() < most && !colors.iter().any(near) {
            colors.push(color);
        }
    }
    colors
}

/// The weight of each color of a picture, of 16 levels a part, with the sums of
/// the parts of its pixels and their count.
fn colors_seen(picture: &Picture) -> Option<Vec<(u32, [u32; 4])>> {
    const SIDE: i32 = 64;
    let source = desk_render::picture_surface(picture)?;
    let mut small = cairo::ImageSurface::create(cairo::Format::ARgb32, SIDE, SIDE).ok()?;
    {
        let cr = cairo::Context::new(&small).ok()?;
        let side = f64::from(SIDE);
        cr.scale(
            side / f64::from(source.width()),
            side / f64::from(source.height()),
        );
        cr.set_source_surface(&source, 0.0, 0.0).ok()?;
        // The colors as they are, with none between two.
        cr.source().set_filter(cairo::Filter::Nearest);
        cr.paint().ok()?;
    }
    let mut seen: HashMap<[u32; 3], (u32, [u32; 4])> = HashMap::new();
    for pixel in small.data().ok()?.as_chunks::<4>().0 {
        let pixel = u32::from_ne_bytes(*pixel);
        let [alpha, red, green, blue] = [24, 16, 8, 0].map(|by| (pixel >> by) & 0xff);
        // Little of the picture is there.
        if alpha < 128 {
            continue;
        }
        let color = [red, green, blue].map(|part| (part * 255 / alpha).min(255));
        let most = color.iter().max().unwrap_or(&0);
        let least = color.iter().min().unwrap_or(&0);
        let (weight, sum) = seen.entry(color.map(|part| part / 16)).or_default();
        *weight += 16 + (most - least);
        for (sum, part) in sum.iter_mut().zip(color.into_iter().chain([1])) {
            *sum += part;
        }
    }
    Some(seen.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A large picture made small is smooth: the lines between its pixels
    /// give the color between theirs.
    #[test]
    fn a_thumbnail_has_the_colors_between() {
        let lines: String = (0..320)
            .map(|x| format!("<rect x='{}' width='1' height='640'/>", x * 2))
            .collect();
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='640' height='640'>\
             <rect width='640' height='640' fill='#fff'/>{lines}</svg>"
        );
        let picture = Picture::from_svg(svg.into_bytes(), 640.0, 640.0).unwrap();
        let small = thumbnail(&picture, 20, 20).unwrap();
        let mut pixels = vec![0; 40 * 40 * 4];
        small.download(&mut pixels, 40 * 4);
        let middle = &pixels[(20 * 40 + 20) * 4..][..3];
        assert!(
            middle.iter().all(|part| (90..165).contains(part)),
            "{middle:?}"
        );
    }

    #[test]
    fn b300_the_main_color_of_a_picture() {
        // White paper with a green box over a third, and a thin red line.
        let svg = |inside: &str| {
            let svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='90' height='90'>{inside}</svg>"
            );
            Picture::from_svg(svg.into_bytes(), 90.0, 90.0).unwrap()
        };
        let paper = "<rect width='90' height='90' fill='#fff'/>";
        let green = "<rect width='90' height='30' fill='#1ea03c'/>";
        let both = svg(&format!("{paper}{green}"));
        assert_eq!(main_color(&both), Some(Rgba::rgb(0x1e, 0xa0, 0x3c)));
        // One color alone, and nothing at all.
        assert_eq!(main_color(&svg(paper)), Some(Rgba::WHITE));
        assert_eq!(main_color(&svg("")), None);
        // Of several, the ones most seen, and no two alike (NS-1729).
        let near = "<rect width='45' height='30' fill='#28aa46'/>";
        let blue = "<rect y='30' width='90' height='15' fill='#1c71d8'/>";
        let all = svg(&format!("{paper}{green}{near}{blue}"));
        let colors = main_colors(&all, 6);
        assert_eq!(colors.len(), 3, "{colors:?}");
        assert!(colors.contains(&Rgba::rgb(0x1c, 0x71, 0xd8)) && colors.contains(&Rgba::WHITE));
        assert_eq!(main_colors(&all, 2).len(), 2);
    }

    #[test]
    fn a_file_is_read_up_to_a_bound() {
        // Second review of RV batch 5: a file whose size was not known was
        // refused; it is read up to the bound instead.
        let path = std::env::temp_dir().join(format!("desk-bounded-{}", std::process::id()));
        std::fs::write(&path, vec![7u8; 100_000]).unwrap();
        let file = gtk::gio::File::for_path(&path);
        assert_eq!(load_bounded(&file, 100_000).map(|b| b.len()), Some(100_000));
        assert_eq!(load_bounded(&file, 99_999), None);
        std::fs::remove_file(&path).unwrap();
        // A pipe has no size: what it gives is still bounded.
        let file = gtk::gio::File::for_path("/proc/self/status");
        assert!(file_size(&file).is_none_or(|size| size == 0));
        assert!(load_bounded(&file, 1 << 20).is_some_and(|b| !b.is_empty()));
        assert_eq!(load_bounded(&file, 10), None);
    }

    #[test]
    fn w116_an_obj_comes_with_its_files_and_none_from_outside() {
        let dir = std::env::temp_dir().join(format!("desk-obj-{}", std::process::id()));
        let inside = dir.join("model");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(inside.join("pictures")).unwrap();
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../desk-3d/tests/data/obj");
        for name in ["box.obj", "box materials.mtl", "pictures/wood.png"] {
            std::fs::copy(format!("{data}/{name}"), inside.join(name)).unwrap();
        }
        let model = model_from_file(&gtk::gio::File::for_path(inside.join("box.obj"))).unwrap();
        assert_eq!(model.format(), desk_model::ModelFormat::Glb);
        let scene = model.scene().unwrap();
        assert_eq!((scene.triangle_count(), scene.textures.len()), (12, 1));
        // A library that is a link out of the folder is not read.
        std::fs::rename(inside.join("box materials.mtl"), dir.join("outside.mtl")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside.mtl"), inside.join("box materials.mtl"))
            .unwrap();
        let model = model_from_file(&gtk::gio::File::for_path(inside.join("box.obj"))).unwrap();
        assert!(model.scene().unwrap().textures.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn w108_w115_w116_a_file_is_told_by_what_it_holds() {
        let dir = std::env::temp_dir().join(format!("desk-content-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            content_from_file(&gtk::gio::File::for_path(path))
        };
        // The name says nothing of what the file is, and is kept.
        let sound = read("song.png", b"RIFF\0\0\0\0WAVE");
        let Some(FileContent::Media(sound)) = sound else {
            panic!("no sound");
        };
        assert_eq!(sound.name.as_deref(), Some("song.png"));
        let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, 60, 40).unwrap();
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        let Some(FileContent::Picture(image)) = read("photo.wav", &png) else {
            panic!("no image");
        };
        assert_eq!(image.name.as_deref(), Some("photo.wav"));
        // A small picture of it, for a list on a sharp screen.
        let small = thumbnail(&image, 44, 32).unwrap();
        assert_eq!((small.width(), small.height()), (88, 64));
        let object = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../desk-3d/tests/data/obj/box.obj"
        );
        let object = read("box", &std::fs::read(object).unwrap());
        assert!(matches!(object, Some(FileContent::Model(_))));
        assert!(read("notes.txt", b"Only words").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn w108_svg_and_heic_pictures_are_given_to_gtk_as_their_pixels() {
        // GTK may read neither: the clipboard and the menus take their
        // pixels.
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30"/>"#;
        let svg = Picture::from_svg(svg.to_vec(), 40.0, 30.0).unwrap();
        let pixels = texture(&svg).unwrap();
        assert_eq!((pixels.width(), pixels.height()), (80, 60));
        let heic = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/fixtures/images/gradient-64x48.heic"
        ))
        .unwrap();
        let heic = Picture::from_heic(heic, 64, 48).unwrap();
        let pixels = texture(&heic).unwrap();
        assert_eq!((pixels.width(), pixels.height()), (64, 48));
    }

    #[test]
    fn b125_lists_desk_has_sixty_pictures_for_image_bullets() {
        let pictures: Vec<Picture> = (0..READY).filter_map(ready).collect();
        assert_eq!(pictures.len(), 60);
        for (index, picture) in pictures.iter().enumerate() {
            assert_eq!((picture.width(), picture.height()), (64, 64));
            assert!(!pictures[..index].contains(picture), "{index} is a copy");
        }
        assert_eq!(ready_name(0), "Ball, Blue");
        assert_eq!(ready_name(PER_ROW * 2 + 4), "Star, Red");
    }
}

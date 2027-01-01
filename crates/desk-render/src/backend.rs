// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Cairo back end: painting display lists on a Cairo context, and
//! writing them as PDF.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use cairo::{
    Context, FontFace, FontOptions, HintMetrics, HintStyle, Matrix, PdfMetadata, PdfSurface,
    SvgSurface, SvgUnit,
};
use desk_model::{Metadata, Rgba};
use desk_text::Font;

use crate::display::{DisplayList, GlyphOutline, Item, LinkTarget, Paint, PathOp};
use crate::tags::{Structure, Tagging};

/// Why drawing or writing failed.
#[derive(Debug)]
pub enum RenderError {
    /// Cairo failed.
    Cairo(cairo::Error),
    /// FreeType could not open a font.
    Font(freetype::Error),
    /// The PDF could not be written.
    Io(std::io::Error),
    /// The PDF could not be encrypted.
    Encrypt(String),
    /// The structure of the PDF could not be written.
    Tags(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cairo(error) => write!(f, "Cairo failed: {error}"),
            Self::Font(error) => write!(f, "a font could not be opened: {error}"),
            Self::Io(error) => write!(f, "the file could not be written: {error}"),
            Self::Encrypt(error) => write!(f, "the PDF could not be encrypted: {error}"),
            Self::Tags(error) => write!(f, "the PDF could not be tagged: {error}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<cairo::Error> for RenderError {
    fn from(error: cairo::Error) -> Self {
        Self::Cairo(error)
    }
}

impl From<freetype::Error> for RenderError {
    fn from(error: freetype::Error) -> Self {
        Self::Font(error)
    }
}

impl From<std::io::Error> for RenderError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Paints display lists with Cairo, keeping the fonts it has opened.
pub struct Painter {
    library: freetype::Library,
    faces: HashMap<(u64, u32, String), FontFace>,
    /// The pictures decoded so far.
    pictures: Vec<(desk_model::Picture, cairo::ImageSurface)>,
    /// The pictures with their colors changed, by what changed them.
    adjusted: Vec<(AdjustedKey, cairo::ImageSurface)>,
    /// The SVG pictures read so far, newest last (W108).
    svgs: Vec<(desk_model::Picture, librsvg_rebind::Handle)>,
    /// The first page of the PDFs placed as pictures read so far, newest
    /// last: Poppler read each again at each paint (B-057).
    pdfs: Vec<(desk_model::Picture, poppler::Page)>,
    /// The scenes of the 3D models read so far, newest last, none for a
    /// file that could not be read (W116).
    scenes: Vec<(std::sync::Arc<[u8]>, Option<SharedScene>)>,
    /// The 3D models drawn so far, by the file, the turn and the pixels.
    models: Vec<(ModelKey, cairo::ImageSurface)>,
    /// The most pixels a point that pictures are drawn with, none for as
    /// many as they have: the Image Quality of a PDF (EXP-05, W173).
    image_resolution: Option<f64>,
    /// How many pixels a unit of the context has on the screen, none when
    /// what is drawn is not only looked at: a file or a print (B-287).
    screen: Option<f64>,
    /// The pictures made smaller for the image resolution, by the picture
    /// they come from, held so that it stays the same, and their pixels:
    /// a picture drawn many times is embedded once.
    reduced: Vec<((cairo::ImageSurface, i32, i32), cairo::ImageSurface)>,
    /// The elements of the PDF being drawn, when it is tagged and what is
    /// drawn next is in none yet.
    structure: Option<Structure>,
}

/// A scene of a 3D model, read once and shared.
type SharedScene = std::sync::Arc<desk_3d::Scene>;

/// A 3D model as drawn: its file, held so that its bytes stay where they
/// are, its turn, and the pixels of the picture.
#[derive(Clone)]
struct ModelKey {
    data: std::sync::Arc<[u8]>,
    turn: (i32, i32, i32),
    /// The moment of its animation, in milliseconds, while it plays.
    moment: Option<u32>,
    size: (u32, u32),
}

impl PartialEq for ModelKey {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.data, &other.data)
            && self.turn == other.turn
            && self.moment == other.moment
            && self.size == other.size
    }
}

/// The longest side, in pixels, that a 3D model is drawn at.
const MAX_MODEL_SIDE: f64 = 2048.0;

impl Painter {
    /// A painter with no fonts open yet.
    pub fn new() -> Result<Self, RenderError> {
        Ok(Self {
            library: freetype::Library::init()?,
            faces: HashMap::new(),
            pictures: Vec::new(),
            adjusted: Vec::new(),
            svgs: Vec::new(),
            pdfs: Vec::new(),
            scenes: Vec::new(),
            models: Vec::new(),
            image_resolution: None,
            screen: None,
            reduced: Vec::new(),
            structure: None,
        })
    }

    /// Draws for a screen that has `pixels` for each unit of the context:
    /// the colors of a picture with more pixels than its place there are
    /// adjusted on a smaller copy, which looks the same and is ready while a
    /// slider moves (B-287), and a fill draws such a copy too. None, as at
    /// first, takes every pixel.
    pub fn set_screen(&mut self, pixels: Option<f64>) {
        self.screen = pixels.filter(|p| p.is_finite() && *p > 0.0);
    }

    /// Draws pictures with at most `pixels` a point of the page, or with
    /// all of theirs when none, as the Image Quality of the PDF export
    /// chooses (EXP-05): a picture with more is made smaller first, which
    /// makes the PDF smaller. Vector pictures stay as they are.
    pub fn set_image_resolution(&mut self, pixels: Option<f64>) {
        self.image_resolution = pixels.filter(|p| *p > 0.0);
        self.reduced.clear();
    }

    /// The scene of a 3D model, read once.
    fn scene(&mut self, model: &desk_model::Model3d) -> Option<std::sync::Arc<desk_3d::Scene>> {
        let data = model.shared_data();
        if let Some(at) = self
            .scenes
            .iter()
            .position(|(d, _)| std::sync::Arc::ptr_eq(d, &data))
        {
            let entry = self.scenes.remove(at);
            let scene = entry.1.clone();
            self.scenes.push(entry);
            return scene;
        }
        let scene = desk_3d::read(&data).ok().map(std::sync::Arc::new);
        if self.scenes.len() >= 8 {
            self.scenes.remove(0);
        }
        self.scenes.push((data, scene.clone()));
        scene
    }

    /// The picture of a 3D model, turned as it says, of so many pixels;
    /// none when its file cannot be read.
    fn model(
        &mut self,
        model: &desk_model::Model3d,
        width: u32,
        height: u32,
    ) -> Option<cairo::ImageSurface> {
        let key = ModelKey {
            data: model.shared_data(),
            turn: (model.yaw, model.pitch, model.roll),
            moment: model.moment,
            size: (width, height),
        };
        if let Some(at) = self.models.iter().position(|(k, _)| *k == key) {
            return Some(used(&mut self.models, at));
        }
        let scene = self.scene(model)?;
        let seconds = model.moment.map(|ms| ms as f32 / 1000.0);
        let surface = model_surface(&scene, model.view(), seconds, width, height)?;
        evict(&mut self.models, 16, surface_bytes(&surface));
        self.models.push((key, surface.clone()));
        Some(surface)
    }

    /// The SVG picture read by librsvg, kept so that it is not read
    /// again at each paint.
    fn svg(&mut self, picture: &desk_model::Picture) -> Option<librsvg_rebind::Handle> {
        if let Some(at) = self
            .svgs
            .iter()
            .position(|(p, _)| p.same_data(picture) || p == picture)
        {
            let entry = self.svgs.remove(at);
            let handle = entry.1.clone();
            self.svgs.push(entry);
            return Some(handle);
        }
        let handle = svg_handle(picture.data())?;
        if self.svgs.len() >= 16 {
            self.svgs.remove(0);
        }
        self.svgs.push((picture.clone(), handle.clone()));
        Some(handle)
    }

    /// The first page of a PDF placed as a picture, kept so that it is
    /// not read again at each paint (B-057).
    fn pdf(&mut self, picture: &desk_model::Picture) -> Option<poppler::Page> {
        if let Some(at) = self
            .pdfs
            .iter()
            .position(|(p, _)| p.same_data(picture) || p == picture)
        {
            let entry = self.pdfs.remove(at);
            let page = entry.1.clone();
            self.pdfs.push(entry);
            return Some(page);
        }
        let page = pdf_page(picture.data())?;
        if self.pdfs.len() >= 16 {
            self.pdfs.remove(0);
        }
        self.pdfs.push((picture.clone(), page.clone()));
        Some(page)
    }

    /// The picture decoded, or `None` when Cairo cannot read it.
    fn picture(&mut self, picture: &desk_model::Picture) -> Option<cairo::ImageSurface> {
        if let Some(at) = self
            .pictures
            .iter()
            .position(|(p, _)| p.same_data(picture) || p == picture)
        {
            return Some(used(&mut self.pictures, at));
        }
        let surface = picture_surface(picture)?;
        // A bound on the memory of long sessions: on the pictures, and on
        // their pixels, which a few large ones fill.
        evict(&mut self.pictures, 64, surface_bytes(&surface));
        self.pictures.push((picture.clone(), surface.clone()));
        Some(surface)
    }

    /// Sets what fills glyphs as the source: their gradient or picture,
    /// or their color (PXV-04).
    fn set_glyph_paint(
        &mut self,
        cr: &Context,
        paint: Option<&Paint>,
        color: Rgba,
    ) -> Result<(), RenderError> {
        match paint {
            Some(Paint::Image {
                picture,
                rect,
                tile,
                ..
            }) => self.set_picture(cr, picture, *rect, *tile),
            Some(paint) => set_paint(cr, paint),
            None => {
                set_color(cr, color);
                Ok(())
            }
        }
    }

    /// Sets a picture as the source, over a rectangle of the page, or
    /// repeated from it.
    fn set_picture(
        &mut self,
        cr: &Context,
        picture: &desk_model::Picture,
        rect: (f32, f32, f32, f32),
        tile: bool,
    ) -> Result<(), RenderError> {
        let Some(surface) = self.picture(picture) else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
            return Ok(());
        };
        let size = (rect.2, rect.3);
        let mut surface = self.limited(cr, surface, size);
        // On a screen, a photo that fills many cells is made small once.
        let step = self.screen_step(cr, &surface, size);
        if step > 1 {
            surface = self.shrunk(surface.clone(), step).unwrap_or(surface);
        }
        let (x, y, w, h) = rect;
        let pattern = cairo::SurfacePattern::create(&surface);
        let (sw, sh) = (
            f64::from(surface.width().max(1)),
            f64::from(surface.height().max(1)),
        );
        let (w, h) = (f64::from(w).max(1e-3), f64::from(h).max(1e-3));
        // From the page to the pixels of the picture.
        let mut matrix = Matrix::identity();
        matrix.scale(sw / w, sh / h);
        matrix.translate(-f64::from(x), -f64::from(y));
        pattern.set_matrix(matrix);
        pattern.set_filter(cairo::Filter::Good);
        pattern.set_extend(if tile {
            cairo::Extend::Repeat
        } else {
            cairo::Extend::None
        });
        cr.set_source(&pattern)?;
        Ok(())
    }

    /// A picture with a color taken out and its colors adjusted
    /// (OBJ-06, OBJ-07), made once, to draw into `size`: with all its
    /// pixels, or on a screen with about those of its place (B-287).
    fn adjusted_picture(
        &mut self,
        cr: &Context,
        picture: &desk_model::Picture,
        alpha: &[desk_model::AlphaSeed],
        kept: Option<&desk_model::AlphaOutline>,
        adjust: desk_model::Adjustments,
        size: (f32, f32),
    ) -> Option<cairo::ImageSurface> {
        let source = self.picture(picture)?;
        let shrunk = if adjust.is_none() {
            1
        } else {
            self.screen_step(cr, &source, size)
        };
        let key = AdjustedKey {
            picture: picture.clone(),
            alpha: alpha.to_vec(),
            kept: kept.cloned(),
            adjust,
            shrunk,
        };
        if let Some(at) = self.adjusted.iter().position(|(k, _)| *k == key) {
            return Some(used(&mut self.adjusted, at));
        }
        let surface = if shrunk > 1 {
            // Instant Alpha looks at every pixel, once for all the moves
            // of a slider.
            let cut = if alpha.is_empty() && kept.is_none() {
                source
            } else {
                let plain = desk_model::Adjustments::default();
                self.adjusted_picture(cr, picture, alpha, kept, plain, size)?
            };
            let small = self.shrunk(cut, shrunk)?;
            adjusted_pixels(&small, &[], None, adjust, shrunk).ok()?
        } else {
            adjusted_surface(&source, alpha, kept, adjust).ok()?
        };
        evict(&mut self.adjusted, 16, surface_bytes(&surface));
        self.adjusted.push((key, surface.clone()));
        Some(surface)
    }

    /// How many pixels of a picture, along each side, one of its copy for
    /// the screen stands for: as many as leave the copy no smaller than its
    /// place of `size` there, and 1 where every pixel counts.
    fn screen_step(&self, cr: &Context, picture: &cairo::ImageSurface, size: (f32, f32)) -> usize {
        let Some(pixels) = self.screen else {
            return 1;
        };
        let along = |dx: f64, dy: f64| {
            cr.user_to_device_distance(dx, dy)
                .map_or(f64::INFINITY, |(a, b)| (a.hypot(b) * pixels).max(1.0))
        };
        let across = f64::from(picture.width()) / along(f64::from(size.0), 0.0);
        let down = f64::from(picture.height()) / along(0.0, f64::from(size.1));
        (across.min(down) as usize).max(1)
    }

    /// The copy of a picture with a pixel for each `step` by `step` of its
    /// own, made once.
    fn shrunk(&mut self, surface: cairo::ImageSurface, step: usize) -> Option<cairo::ImageSurface> {
        let small = |side: i32| (side as usize).div_ceil(step).max(1) as i32;
        let (w, h) = (small(surface.width()), small(surface.height()));
        let same = |(kept, kw, kh): &(cairo::ImageSurface, i32, i32)| {
            kept.to_raw_none() == surface.to_raw_none() && (*kw, *kh) == (w, h)
        };
        if let Some(at) = self.reduced.iter().position(|(key, _)| same(key)) {
            return Some(used(&mut self.reduced, at));
        }
        let smaller = mean_of_steps(&surface, step).ok()?;
        evict(&mut self.reduced, 64, surface_bytes(&smaller));
        self.reduced.push(((surface, w, h), smaller.clone()));
        Some(smaller)
    }

    fn face(&mut self, font: &Font) -> Result<FontFace, RenderError> {
        // A face for each weight of a variable font: a PDF has one font for
        // each face.
        let key = (font.file.data.id(), font.file.index, font.variations());
        if let Some(face) = self.faces.get(&key) {
            return Ok(face.clone());
        }
        let font = &font.file;
        // Cairo keeps the FreeType face, and the face its copy of the font.
        let bytes = Rc::new(font.data.data().to_vec());
        let ft = self.library.new_memory_face(bytes, font.index as isize)?;
        let face = FontFace::create_from_ft(&ft)?;
        self.faces.insert(key, face.clone());
        Ok(face)
    }

    fn set_font(&mut self, cr: &Context, font: &Font, size: f32) -> Result<(), RenderError> {
        let options = cr.font_options()?;
        options.set_variations(Some(&font.variations()));
        cr.set_font_options(&options);
        cr.set_font_face(&self.face(font)?);
        let size = f64::from(size);
        cr.set_font_matrix(Matrix::new(size, 0.0, 0.0, size, 0.0, 0.0));
        Ok(())
    }

    /// Paints a display list on a context, with the page at the origin
    /// and one unit per point.
    pub fn paint(&mut self, cr: &Context, list: &DisplayList) -> Result<(), RenderError> {
        // Glyphs at their exact positions, as the layout measured them.
        let mut options = FontOptions::new()?;
        options.set_hint_style(HintStyle::None);
        options.set_hint_metrics(HintMetrics::Off);
        cr.set_font_options(&options);
        self.paint_items(cr, &list.items)
    }

    fn paint_items(&mut self, cr: &Context, items: &[Item]) -> Result<(), RenderError> {
        // A screen shows a part of a large sheet, and is not drawn the rest.
        let sight = self.screen.map(|_| cr.clip_extents()).transpose()?;
        for item in items {
            if self.paint_tagged(cr, item)? || sight.is_some_and(|s| out_of(s, item)) {
                continue;
            }
            match item {
                Item::Tagged { items, .. } => self.paint_items(cr, items)?,
                Item::Glyphs {
                    font,
                    size,
                    color,
                    glyphs,
                    text,
                    clusters,
                    outline,
                    paint,
                } => {
                    self.set_font(cr, font, *size)?;
                    let glyphs = cairo_glyphs(glyphs);
                    self.set_glyph_paint(cr, paint.as_ref(), *color)?;
                    let hollow = outline.filter(|outline| !outline.filled);
                    if let Some(outline) = hollow {
                        stroke_glyphs(cr, &glyphs, &outline, *size)?;
                        // The text itself, all but invisible, so that a
                        // PDF keeps it to select and search, as the text
                        // that Pages strokes.
                        set_color(cr, Rgba { a: 1, ..*color });
                    }
                    if clusters.is_empty() {
                        cr.show_glyphs(&glyphs)?;
                    } else {
                        // With the text, so that ligatures read as the
                        // letters they join.
                        let clusters: Vec<cairo::TextCluster> = clusters
                            .iter()
                            .map(|&(bytes, glyphs)| {
                                cairo::TextCluster::new(bytes as i32, glyphs as i32)
                            })
                            .collect();
                        cr.show_text_glyphs(
                            text,
                            &glyphs,
                            &clusters,
                            cairo::TextClusterFlags::None,
                        )?;
                    }
                    // The tint of a picture goes over it, inside the
                    // letters (OBJ-42, PXV-04).
                    if hollow.is_none()
                        && let Some(Paint::Image {
                            tint: Some(tint), ..
                        }) = paint
                        && tint.a > 0
                    {
                        cr.new_path();
                        cr.glyph_path(&glyphs);
                        set_color(cr, *tint);
                        cr.fill()?;
                    }
                    if let Some(outline) = outline.filter(|outline| outline.filled) {
                        self.set_glyph_paint(cr, paint.as_ref(), *color)?;
                        stroke_glyphs(cr, &glyphs, &outline, *size)?;
                    }
                }
                Item::Shadow {
                    font,
                    size,
                    color,
                    glyphs,
                    offset,
                    blur,
                } => {
                    self.set_font(cr, font, *size)?;
                    paint_shadow(cr, &cairo_glyphs(glyphs), *color, *offset, *blur)?;
                }
                Item::Stroke {
                    points,
                    closed,
                    width,
                    color,
                    dashes,
                } => {
                    let Some(((x, y), rest)) = points.split_first() else {
                        continue;
                    };
                    if !drawn_width(*width) {
                        continue;
                    }
                    set_color(cr, *color);
                    cr.set_line_width(f64::from(*width));
                    cr.set_line_cap(cairo::LineCap::Butt);
                    cr.set_line_join(cairo::LineJoin::Miter);
                    let ends = closed.then_some(&points[0]);
                    let along = points.windows(2).map(|p| distance(p[0], p[1]));
                    let back = ends.map_or(0.0, |e| distance(points[points.len() - 1], *e));
                    let long = along.sum::<f64>() + back;
                    cr.set_dash(&dash_pattern(dashes, long), 0.0);
                    cr.move_to(f64::from(*x), f64::from(*y));
                    for (x, y) in rest {
                        cr.line_to(f64::from(*x), f64::from(*y));
                    }
                    if *closed {
                        cr.close_path();
                    }
                    cr.stroke()?;
                    cr.set_dash(&[], 0.0);
                }
                Item::Image {
                    picture,
                    x,
                    y,
                    width,
                    height,
                } => {
                    if !drawn_rect(*width, *height) {
                        continue;
                    }
                    if picture.format() == desk_model::PictureFormat::Pdf {
                        if let Some(page) = self.pdf(picture) {
                            paint_pdf(cr, &page, (*x, *y, *width, *height))?;
                        }
                        continue;
                    }
                    if picture.format() == desk_model::PictureFormat::Svg {
                        if let Some(handle) = self.svg(picture) {
                            paint_svg(cr, &handle, picture, (*x, *y, *width, *height))?;
                        }
                        continue;
                    }
                    let Some(surface) = self.picture(picture) else {
                        continue;
                    };
                    let surface = self.limited(cr, surface, (*width, *height));
                    paint_surface(cr, &surface, (*x, *y, *width, *height))?;
                }
                Item::Model { model, rect } => {
                    let (x, y, width, height) = *rect;
                    if !drawn_rect(width, height) {
                        continue;
                    }
                    // As many pixels as the device shows, or at 300 dots
                    // an inch for print.
                    let device = |dx: f64, dy: f64| {
                        cr.user_to_device_distance(dx, dy)
                            .map_or(1.0, |(a, b)| a.hypot(b))
                    };
                    let print = if matches!(
                        cr.target().type_(),
                        cairo::SurfaceType::Pdf | cairo::SurfaceType::Svg | cairo::SurfaceType::Ps
                    ) {
                        300.0 / 72.0
                    } else {
                        1.0
                    };
                    let mut pw = f64::from(width) * device(1.0, 0.0) * print;
                    let mut ph = f64::from(height) * device(0.0, 1.0) * print;
                    let fit = (MAX_MODEL_SIDE / pw.max(ph)).min(1.0);
                    pw = (pw * fit).ceil().max(1.0);
                    ph = (ph * fit).ceil().max(1.0);
                    cr.save()?;
                    match self.model(model, pw as u32, ph as u32) {
                        Some(surface) => {
                            cr.translate(f64::from(x), f64::from(y));
                            cr.scale(f64::from(width) / pw, f64::from(height) / ph);
                            cr.set_source_surface(&surface, 0.0, 0.0)?;
                            cr.source().set_filter(cairo::Filter::Good);
                            cr.paint()?;
                        }
                        None => {
                            // A model that cannot be read shows as a gray
                            // frame with a cross.
                            let (x, y, w, h) = (
                                f64::from(x),
                                f64::from(y),
                                f64::from(width),
                                f64::from(height),
                            );
                            cr.set_source_rgba(0.5, 0.5, 0.5, 0.15);
                            cr.rectangle(x, y, w, h);
                            cr.fill()?;
                            cr.set_source_rgba(0.5, 0.5, 0.5, 0.6);
                            cr.set_line_width(1.0);
                            cr.rectangle(x, y, w, h);
                            cr.move_to(x, y);
                            cr.line_to(x + w, y + h);
                            cr.move_to(x + w, y);
                            cr.line_to(x, y + h);
                            cr.stroke()?;
                        }
                    }
                    cr.restore()?;
                }
                Item::Rect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } => {
                    set_color(cr, *color);
                    cr.rectangle(
                        f64::from(*x),
                        f64::from(*y),
                        f64::from(*width),
                        f64::from(*height),
                    );
                    self.keep_tags(cr)?;
                    cr.fill()?;
                }
                Item::Path { path, fill, stroke } => {
                    cr.new_path();
                    trace(cr, path);
                    if let Some(paint) = fill {
                        self.keep_tags(cr)?;
                        if let Paint::Image {
                            picture,
                            rect,
                            tile,
                            tint,
                        } = paint
                        {
                            self.set_picture(cr, picture, *rect, *tile)?;
                            // The tint goes over the picture, inside the
                            // path (OBJ-42).
                            if let Some(tint) = tint.filter(|t| t.a > 0) {
                                cr.fill_preserve()?;
                                set_color(cr, tint);
                            }
                        } else {
                            set_paint(cr, paint)?;
                        }
                        if stroke.is_some() {
                            cr.fill_preserve()?;
                        } else {
                            cr.fill()?;
                        }
                    }
                    if let Some((stroke, brush)) = stroke
                        .as_ref()
                        .filter(|s| drawn_width(s.width))
                        .and_then(|s| Some((s, s.brush?)))
                    {
                        // The line of a pen or brush is a shape to fill
                        // (B-044), its nib held as on the page however
                        // the object is turned or flipped.
                        let nib = nib_here(cr);
                        cr.save()?;
                        cr.new_path();
                        trace(cr, &crate::brush::outline(path, stroke.width, brush, nib));
                        set_color(cr, stroke.color);
                        cr.set_fill_rule(cairo::FillRule::Winding);
                        cr.fill()?;
                        cr.restore()?;
                    } else if let Some(stroke) = stroke.as_ref().filter(|s| drawn_width(s.width)) {
                        set_color(cr, stroke.color);
                        cr.set_line_width(f64::from(stroke.width));
                        if stroke.round {
                            cr.set_line_cap(cairo::LineCap::Round);
                            cr.set_line_join(cairo::LineJoin::Round);
                        } else {
                            cr.set_line_cap(cairo::LineCap::Butt);
                            cr.set_line_join(cairo::LineJoin::Miter);
                        }
                        cr.set_dash(&dash_pattern(&stroke.dashes, path_length(path)), 0.0);
                        cr.stroke()?;
                        cr.set_dash(&[], 0.0);
                    }
                    cr.new_path();
                }
                Item::AdjustedImage {
                    picture,
                    alpha,
                    kept,
                    adjust,
                    rect,
                } => {
                    let Some(surface) = self.adjusted_picture(
                        cr,
                        picture,
                        alpha,
                        kept.as_ref(),
                        *adjust,
                        (rect.2, rect.3),
                    ) else {
                        continue;
                    };
                    let surface = self.limited(cr, surface, (rect.2, rect.3));
                    paint_surface(cr, &surface, *rect)?;
                }
                Item::ClippedTo { path, items } => {
                    cr.save()?;
                    cr.new_path();
                    trace(cr, path);
                    cr.clip();
                    self.paint_items(cr, items)?;
                    cr.restore()?;
                }
                Item::Clipped { rect, items } => {
                    cr.save()?;
                    let (x, y, w, h) = *rect;
                    cr.rectangle(f64::from(x), f64::from(y), f64::from(w), f64::from(h));
                    cr.clip();
                    self.paint_items(cr, items)?;
                    cr.restore()?;
                }
                Item::CastShadow {
                    items,
                    offset,
                    blur,
                    color,
                } => self.paint_cast_shadow(cr, items, *offset, *blur, *color)?,
                Item::Reflection { items, opacity } => {
                    self.paint_reflection(cr, items, *opacity)?;
                }
                Item::Group {
                    transform,
                    opacity,
                    items,
                } => {
                    if *opacity <= 0.0 {
                        continue;
                    }
                    let [xx, yx, xy, yy, x0, y0] = transform.map(f64::from);
                    cr.save()?;
                    cr.transform(Matrix::new(xx, yx, xy, yy, x0, y0));
                    if *opacity < 1.0 {
                        cr.push_group();
                        self.paint_items(cr, items)?;
                        cr.pop_group_to_source()?;
                        cr.paint_with_alpha(f64::from(*opacity))?;
                    } else {
                        self.paint_items(cr, items)?;
                    }
                    cr.restore()?;
                }
            }
        }
        Ok(())
    }

    /// Paints an item of a tagged PDF that is one piece of its content, and
    /// marks it: as part of its elements, or as an artifact when nothing
    /// in it is in one. An item with pieces in it is left to be painted,
    /// and so is any other item of what is not tagged.
    fn paint_tagged(&mut self, cr: &Context, item: &Item) -> Result<bool, RenderError> {
        let Some(structure) = &mut self.structure else {
            return Ok(false);
        };
        let tag = match (item, piece(item)) {
            (_, None) => {
                cr.tag_begin("Artifact", "");
                "Artifact"
            }
            // Cairo takes no mark inside what it fades as one, which is
            // then one piece with the first of its elements.
            (Item::Tagged { .. }, Some((path, order)))
            | (Item::Group { opacity: ..1.0, .. }, Some((path, order))) => {
                let role = path.last().map_or("P", |element| element.role());
                let number = structure.content(order, path);
                cr.tag_begin("cairo.content", &format!("tag_name='{role}' id='{number}'"));
                "cairo.content"
            }
            _ => return Ok(false),
        };
        let structure = self.structure.take();
        self.paint_items(cr, std::slice::from_ref(item))?;
        self.structure = structure;
        cr.tag_end(tag);
        Ok(true)
    }

    /// Keeps the tags begun on a page when what is filled next covers it: cairo takes a
    /// box that covers the page as its new start, and forgets what came before. An
    /// empty line makes the path no box.
    fn keep_tags(&self, cr: &Context) -> Result<(), RenderError> {
        if self.screen.is_some() {
            return Ok(());
        }
        let (left, top, right, bottom) = cr.clip_extents()?;
        let (x0, y0, x1, y1) = cr.fill_extents()?;
        if x0 <= left && y0 <= top && x1 >= right && y1 >= bottom {
            cr.move_to(x0, y0);
            cr.line_to(x0, y0);
        }
        Ok(())
    }

    /// Paints items upside down below where they draw, mirrored at their
    /// foot, fading from an opacity there to nothing over half their
    /// height, as the reflection of Pages (OBJ-38).
    fn paint_reflection(
        &mut self,
        cr: &Context,
        items: &[Item],
        opacity: f32,
    ) -> Result<(), RenderError> {
        if opacity <= 0.0 {
            return Ok(());
        }
        let recording = cairo::RecordingSurface::create(cairo::Content::ColorAlpha, None)?;
        {
            let rc = Context::new(&recording)?;
            self.paint_items(&rc, items)?;
        }
        let (_, iy, iw, ih) = recording.ink_extents();
        if iw <= 0.0 || ih <= 0.0 {
            return Ok(());
        }
        let foot = iy + ih;
        cr.save()?;
        cr.push_group();
        cr.transform(Matrix::new(1.0, 0.0, 0.0, -1.0, 0.0, 2.0 * foot));
        cr.set_source_surface(&recording, 0.0, 0.0)?;
        cr.paint()?;
        cr.pop_group_to_source()?;
        let fade = cairo::LinearGradient::new(0.0, foot, 0.0, foot + ih / 2.0);
        fade.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, f64::from(opacity.min(1.0)));
        fade.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.0);
        cr.mask(&fade)?;
        cr.restore()?;
        Ok(())
    }

    /// Paints the blurred shadow that items cast: their shape, in one
    /// color, blurred and moved by the offset (OBJ-11).
    fn paint_cast_shadow(
        &mut self,
        cr: &Context,
        items: &[Item],
        offset: (f32, f32),
        blur: f32,
        color: Rgba,
    ) -> Result<(), RenderError> {
        if color.a == 0 {
            return Ok(());
        }
        // Where the items draw, in the coordinates of the context.
        let recording = cairo::RecordingSurface::create(cairo::Content::Alpha, None)?;
        {
            let rc = Context::new(&recording)?;
            self.paint_items(&rc, items)?;
        }
        let (ix, iy, iw, ih) = recording.ink_extents();
        if iw <= 0.0 || ih <= 0.0 {
            return Ok(());
        }
        let (sx, sy) = cr.user_to_device_distance(1.0, 1.0)?;
        let scale = sx
            .abs()
            .max(sy.abs())
            .clamp(SHADOW_MIN_SCALE, SHADOW_MAX_SCALE)
            // A large object gets fewer pixels for its shadow.
            .min(SHADOW_MAX_SIDE as f64 / iw.max(ih))
            .max(f64::MIN_POSITIVE);
        let sigma = f64::from(blur.max(0.0)) / 2.0 * scale;
        let radius = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0).round() as usize;
        // Room for the blur on every side.
        let margin = (3 * radius + 1) as f64 / scale;
        let (x0, y0) = (ix - margin, iy - margin);
        let width = ((iw + 2.0 * margin) * scale).ceil() as i32;
        let height = ((ih + 2.0 * margin) * scale).ceil() as i32;
        if width > 2 * SHADOW_MAX_SIDE || height > 2 * SHADOW_MAX_SIDE {
            return Ok(());
        }
        let mut mask = cairo::ImageSurface::create(cairo::Format::A8, width.max(1), height.max(1))?;
        {
            let mc = Context::new(&mask)?;
            mc.scale(scale, scale);
            mc.translate(-x0, -y0);
            mc.set_source_surface(&recording, 0.0, 0.0)?;
            mc.paint()?;
        }
        mask.flush();
        let stride = mask.stride() as usize;
        if radius > 0 {
            let (w, h) = (width.max(1) as usize, height.max(1) as usize);
            let mut data = mask
                .data()
                .map_err(|_| RenderError::Cairo(cairo::Error::SurfaceFinished))?;
            box_blur(&mut data, w, h, stride, radius);
        }
        mask.mark_dirty();
        cr.save()?;
        set_color(cr, color);
        cr.translate(x0 + f64::from(offset.0), y0 + f64::from(offset.1));
        cr.scale(1.0 / scale, 1.0 / scale);
        cr.mask_surface(&mask, 0.0, 0.0)?;
        cr.restore()?;
        Ok(())
    }

    /// A picture drawn into `size` points, with no more pixels than the
    /// image resolution allows on the page there: the same picture when it
    /// has no more, or when no resolution is set.
    fn limited(
        &mut self,
        cr: &Context,
        surface: cairo::ImageSurface,
        size: (f32, f32),
    ) -> cairo::ImageSurface {
        let Some(pixels) = self.image_resolution else {
            return surface;
        };
        // The size on the page, through the scale of the groups around.
        let along = |dx: f64, dy: f64| {
            cr.user_to_device_distance(dx, dy)
                .map_or(dx.abs() + dy.abs(), |(a, b)| a.hypot(b))
        };
        let width = (along(f64::from(size.0), 0.0) * pixels).ceil().max(1.0);
        let height = (along(0.0, f64::from(size.1)) * pixels).ceil().max(1.0);
        if width >= f64::from(surface.width()) && height >= f64::from(surface.height()) {
            return surface;
        }
        let (w, h) = (
            (width as i32).min(surface.width()),
            (height as i32).min(surface.height()),
        );
        let same = |(kept, kw, kh): &(cairo::ImageSurface, i32, i32)| {
            kept.to_raw_none() == surface.to_raw_none() && (*kw, *kh) == (w, h)
        };
        if let Some(at) = self.reduced.iter().position(|(key, _)| same(key)) {
            return used(&mut self.reduced, at);
        }
        // A JPEG is embedded as its file, which the smaller pixels, kept
        // without loss, would not beat unless they are much fewer.
        if let Some(file) = surface.mime_data("image/jpeg") {
            let raw = (w as usize) * (h as usize) * 3;
            if file.len() <= raw / 2 {
                return surface;
            }
        }
        let Ok(smaller) = cairo::ImageSurface::create(surface.format(), w, h) else {
            return surface;
        };
        let drawn = Context::new(&smaller).and_then(|small| {
            small.scale(
                f64::from(w) / f64::from(surface.width().max(1)),
                f64::from(h) / f64::from(surface.height().max(1)),
            );
            small.set_source_surface(&surface, 0.0, 0.0)?;
            small.source().set_filter(cairo::Filter::Best);
            small.paint()
        });
        if drawn.is_err() {
            return surface;
        }
        evict(&mut self.reduced, 64, surface_bytes(&smaller));
        self.reduced.push(((surface, w, h), smaller.clone()));
        smaller
    }

    /// Writes pages as a PDF file, with the document information.
    pub fn write_pdf(
        &mut self,
        pages: &[DisplayList],
        metadata: &Metadata,
        path: impl AsRef<Path>,
    ) -> Result<(), RenderError> {
        let (width, height) = pages.first().map_or((595.0, 842.0), |p| {
            (f64::from(p.width), f64::from(p.height))
        });
        let surface = PdfSurface::new(width, height, path)?;
        self.render_pdf(&surface, pages, metadata, &[])?;
        surface.finish();
        surface.status()?;
        Ok(())
    }

    /// Renders pages as PDF into memory.
    pub fn pdf_bytes(
        &mut self,
        pages: &[DisplayList],
        metadata: &Metadata,
    ) -> Result<Vec<u8>, RenderError> {
        self.pdf_bytes_with_outline(pages, metadata, &[])
    }

    /// Renders pages as PDF into memory, with an outline (W173).
    pub fn pdf_bytes_with_outline(
        &mut self,
        pages: &[DisplayList],
        metadata: &Metadata,
        outline: &[crate::OutlineEntry],
    ) -> Result<Vec<u8>, RenderError> {
        let (width, height) = pages.first().map_or((595.0, 842.0), |p| {
            (f64::from(p.width), f64::from(p.height))
        });
        let surface = PdfSurface::for_stream(width, height, Vec::<u8>::new())?;
        self.render_pdf(&surface, pages, metadata, outline)?;
        let stream = surface.finish_output_stream().map_err(|e| e.error)?;
        Ok(*stream
            .downcast::<Vec<u8>>()
            .expect("the stream is the vector given above"))
    }

    /// The PDF of display lists, with its outline, tagged when given what
    /// its elements come from (SF-15 AC-10), and with a password to open
    /// it when one is given (W173, EXP-08).
    pub fn export_pdf(
        &mut self,
        pages: &[DisplayList],
        metadata: &Metadata,
        outline: &[crate::OutlineEntry],
        tagging: Option<&Tagging>,
        password: Option<&str>,
    ) -> Result<Vec<u8>, RenderError> {
        self.structure = tagging.map(|_| Structure::default());
        let pdf = self.pdf_bytes_with_outline(pages, metadata, outline);
        let structure = self.structure.take();
        let mut pdf = pdf?;
        if let Some((tagging, structure)) = tagging.zip(structure) {
            pdf = structure.finish(&pdf, tagging)?;
        }
        match password {
            Some(password) => encrypt_pdf(&pdf, password),
            None => Ok(pdf),
        }
    }

    /// A page as an SVG image, its size in points, for the pages of a
    /// fixed layout EPUB (W032).
    pub fn svg_bytes(&mut self, page: &DisplayList) -> Result<Vec<u8>, RenderError> {
        let (width, height) = (f64::from(page.width), f64::from(page.height));
        let mut surface = SvgSurface::for_stream(width, height, Vec::<u8>::new())?;
        surface.set_document_unit(SvgUnit::Pt);
        {
            let cr = Context::new(&surface)?;
            self.paint(&cr, page)?;
        }
        let stream = surface.finish_output_stream().map_err(|e| e.error)?;
        Ok(*stream
            .downcast::<Vec<u8>>()
            .expect("the stream is the vector given above"))
    }

    /// A preview of a page, as a PNG image that fits in a square of
    /// `size` pixels, on white (DOC-09).
    pub fn thumbnail_png(&mut self, page: &DisplayList, size: u32) -> Result<Vec<u8>, RenderError> {
        let (width, height) = (
            f64::from(page.width.max(1.0)),
            f64::from(page.height.max(1.0)),
        );
        let scale = f64::from(size) / width.max(height);
        let pixels = |points: f64| ((points * scale).round() as i32).max(1);
        let surface =
            cairo::ImageSurface::create(cairo::Format::Rgb24, pixels(width), pixels(height))?;
        {
            let cr = Context::new(&surface)?;
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.paint()?;
            cr.scale(scale, scale);
            // Each unit of the device is a pixel here.
            let before = self.screen.replace(1.0);
            let painted = self.paint(&cr, page);
            self.screen = before;
            painted?;
        }
        let mut png = Vec::new();
        surface.write_to_png(&mut png).map_err(|e| match e {
            cairo::IoError::Io(error) => RenderError::Io(error),
            cairo::IoError::Cairo(error) => RenderError::Cairo(error),
        })?;
        Ok(png)
    }

    fn render_pdf(
        &mut self,
        surface: &PdfSurface,
        pages: &[DisplayList],
        metadata: &Metadata,
        outline: &[crate::OutlineEntry],
    ) -> Result<(), RenderError> {
        surface.set_metadata(PdfMetadata::Creator, "Desk")?;
        for (key, value) in [
            (PdfMetadata::Title, metadata.title.as_str()),
            (PdfMetadata::Author, metadata.author.as_str()),
            (PdfMetadata::Subject, metadata.comments.as_str()),
            (PdfMetadata::Keywords, &metadata.keywords.join(", ")),
        ] {
            if !value.is_empty() {
                surface.set_metadata(key, value)?;
            }
        }
        let cr = Context::new(surface)?;
        // The destinations that the links and the outline name, so that a
        // name with no place is not named.
        let named: std::collections::HashSet<&str> = pages
            .iter()
            .flat_map(|p| &p.destinations)
            .filter(|(_, (x, y))| x.is_finite() && y.is_finite())
            .map(|(name, _)| name.as_str())
            .collect();
        // A name is placed once, where it first is: cairo keeps the last.
        let mut placed = std::collections::HashSet::new();
        for (at, page) in pages.iter().enumerate() {
            surface.set_size(f64::from(page.width), f64::from(page.height))?;
            self.paint(&cr, page)?;
            if let Some(structure) = &mut self.structure {
                structure.end_page();
            }
            for (name, (x, y)) in &page.destinations {
                if !(x.is_finite() && y.is_finite()) || !placed.insert(name.as_str()) {
                    continue;
                }
                let attributes = format!("name={} x={x} y={y}", quoted(name));
                cr.tag_begin("cairo.dest", &attributes);
                cr.tag_end("cairo.dest");
            }
            for link in &page.links {
                let (x, y, w, h) = &link.rect;
                if ![x, y, w, h].iter().all(|v| v.is_finite()) || *w <= 0.0 || *h <= 0.0 {
                    continue;
                }
                let goes = match &link.target {
                    LinkTarget::Uri(uri) => format!("uri={}", quoted(&ascii(uri))),
                    LinkTarget::Destination(name) if named.contains(name.as_str()) => {
                        format!("dest={}", quoted(name))
                    }
                    LinkTarget::Destination(_) => continue,
                };
                cr.tag_begin("Link", &format!("rect=[{x} {y} {w} {h}] {goes}"));
                cr.tag_end("Link");
                if let Some(structure) = &mut self.structure {
                    structure.link(link.path.as_ref());
                }
            }
            // The elements are written on the last page: after it, they would be on
            // one more, an empty one.
            if let Some(structure) = (self.structure.as_ref()).filter(|_| at + 1 == pages.len()) {
                structure.write(&cr);
            }
            cr.show_page()?;
        }
        // The outline, each entry under the last one of a level above it.
        let mut parents: Vec<(usize, i32)> = Vec::new();
        for entry in outline {
            if !named.contains(entry.destination.as_str()) {
                continue;
            }
            while parents
                .last()
                .is_some_and(|&(level, _)| level >= entry.level)
            {
                parents.pop();
            }
            let parent = parents
                .last()
                .map_or(cairo::PDF_OUTLINE_ROOT, |&(_, id)| id);
            let title: String = entry.title.chars().filter(|c| *c != '\0').collect();
            let id = surface.add_outline(
                parent,
                &title,
                &format!("dest={}", quoted(&entry.destination)),
                cairo::PdfOutline::empty(),
            )?;
            parents.push((entry.level, id));
        }
        Ok(())
    }
}

/// The elements and the order of the first piece of the content of a
/// tagged PDF in an item; none when it has none, as a shadow never has.
fn piece(item: &Item) -> Option<(&crate::tags::Path, u32)> {
    match item {
        Item::Tagged { path, order, .. } => Some((path, *order)),
        Item::Group { items, .. } | Item::Clipped { items, .. } | Item::ClippedTo { items, .. } => {
            items.iter().find_map(piece)
        }
        _ => None,
    }
}

/// An address with its characters beyond ASCII written as the escapes of
/// their UTF-8 bytes, as the URI of a PDF is ASCII (RFC 3986).
fn ascii(uri: &str) -> String {
    let mut out = String::with_capacity(uri.len());
    for c in uri.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut bytes = [0; 4];
            for b in c.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// A string as the attributes of the tags of cairo take it: in single
/// quotes, with its quotes and backslashes escaped and no NUL, which
/// cairo cannot take.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        match c {
            '\0' => {}
            '\'' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn cairo_glyphs(glyphs: &[crate::display::PlacedGlyph]) -> Vec<cairo::Glyph> {
    glyphs
        .iter()
        .map(|g| cairo::Glyph::new(g.id.into(), f64::from(g.x), f64::from(g.y)))
        .collect()
}

/// The fewest pixels per point a shadow is drawn with, so that it looks
/// smooth in a PDF, whose surface counts in points.
const SHADOW_MIN_SCALE: f64 = 4.0;
/// The most, so that a shadow at a high zoom stays small.
const SHADOW_MAX_SCALE: f64 = 8.0;
/// The most pixels along a side of the shadow of an object, before its
/// blur.
const SHADOW_MAX_SIDE: i32 = 4096;

/// Draws the line around glyphs, in the font set on the context and in
/// its own color, or in the paint already set (FMT-04).
fn stroke_glyphs(
    cr: &Context,
    glyphs: &[cairo::Glyph],
    outline: &GlyphOutline,
    size: f32,
) -> Result<(), RenderError> {
    if let Some(color) = outline.color {
        set_color(cr, color);
    }
    let width = f64::from(outline.width);
    cr.new_path();
    cr.glyph_path(glyphs);
    cr.set_line_width(width);
    // The points of a thick line would stick out of the letters.
    let fine = outline.width <= size / 50.0;
    cr.set_line_join(if fine {
        cairo::LineJoin::Miter
    } else {
        cairo::LineJoin::Round
    });
    cr.set_line_cap(if outline.style.is_round() {
        cairo::LineCap::Round
    } else {
        cairo::LineCap::Butt
    });
    let dashes: Vec<f32> = outline
        .style
        .dashes(width)
        .into_iter()
        .map(|dash| dash as f32)
        .collect();
    // No letter has a line longer than this around it.
    let long = 10.0 * f64::from(size) * glyphs.len() as f64;
    cr.set_dash(&dash_pattern(&dashes, long), 0.0);
    cr.stroke()?;
    cr.set_dash(&[], 0.0);
    cr.set_line_cap(cairo::LineCap::Butt);
    Ok(())
}

/// Paints the shadow of glyphs, in the font set on the context: the
/// glyphs drawn into a mask, blurred and moved by `offset`, and painted in
/// `color` (FMT-03). A blur of radius `blur` is about a Gaussian blur with a
/// standard deviation of half the radius, as three box blurs.
fn paint_shadow(
    cr: &Context,
    glyphs: &[cairo::Glyph],
    color: Rgba,
    offset: (f32, f32),
    blur: f32,
) -> Result<(), RenderError> {
    let extents = cr.glyph_extents(glyphs)?;
    if extents.width() <= 0.0 || extents.height() <= 0.0 || color.a == 0 {
        return Ok(());
    }
    let (sx, sy) = cr.user_to_device_distance(1.0, 1.0)?;
    let scale = sx
        .abs()
        .max(sy.abs())
        .clamp(SHADOW_MIN_SCALE, SHADOW_MAX_SCALE)
        // Large text gets fewer pixels for its shadow, as an object does.
        .min(f64::from(SHADOW_MAX_SIDE) / extents.width().max(extents.height()))
        .max(f64::MIN_POSITIVE);
    let sigma = f64::from(blur.max(0.0)) / 2.0 * scale;
    let radius = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0).round() as usize;
    // Room for the blur on every side.
    let margin = (3 * radius + 1) as f64 / scale;
    let x0 = extents.x_bearing() - margin;
    let y0 = extents.y_bearing() - margin;
    let width = ((extents.width() + 2.0 * margin) * scale).ceil();
    let height = ((extents.height() + 2.0 * margin) * scale).ceil();
    // A blur wider than the text leaves no shadow to see: it is not drawn,
    // and the rest of the page is.
    if !(width <= f64::from(2 * SHADOW_MAX_SIDE) && height <= f64::from(2 * SHADOW_MAX_SIDE)) {
        return Ok(());
    }
    let (width, height) = (width as i32, height as i32);
    let x0 = x0 + glyphs.first().map_or(0.0, |g| g.x());
    let y0 = y0 + glyphs.first().map_or(0.0, |g| g.y());
    let Ok(mut mask) = cairo::ImageSurface::create(cairo::Format::A8, width.max(1), height.max(1))
    else {
        return Ok(());
    };
    {
        let mc = Context::new(&mask)?;
        mc.scale(scale, scale);
        mc.translate(-x0, -y0);
        mc.set_font_face(&cr.font_face());
        mc.set_font_matrix(cr.font_matrix());
        mc.set_font_options(&cr.font_options()?);
        mc.show_glyphs(glyphs)?;
    }
    mask.flush();
    let stride = mask.stride() as usize;
    if radius > 0 {
        let (w, h) = (width as usize, height as usize);
        let mut data = mask
            .data()
            .map_err(|_| RenderError::Cairo(cairo::Error::SurfaceFinished))?;
        box_blur(&mut data, w, h, stride, radius);
    }
    mask.mark_dirty();
    cr.save()?;
    set_color(cr, color);
    cr.translate(x0 + f64::from(offset.0), y0 + f64::from(offset.1));
    cr.scale(1.0 / scale, 1.0 / scale);
    cr.mask_surface(&mask, 0.0, 0.0)?;
    cr.restore()?;
    Ok(())
}

/// Blurs an 8-bit image in place with three box blurs each way.
fn box_blur(data: &mut [u8], width: usize, height: usize, stride: usize, radius: usize) {
    let mut line = Vec::new();
    for _ in 0..3 {
        for y in 0..height {
            line.clear();
            line.extend((0..width).map(|x| data[y * stride + x]));
            blur_line(&line, radius, |x, v| data[y * stride + x] = v);
        }
        for x in 0..width {
            line.clear();
            line.extend((0..height).map(|y| data[y * stride + x]));
            blur_line(&line, radius, |y, v| data[y * stride + x] = v);
        }
    }
}

/// Averages each value of a line with the `radius` values on each side,
/// zero past the ends, and gives each average to `out`.
fn blur_line(line: &[u8], radius: usize, mut out: impl FnMut(usize, u8)) {
    let window = (2 * radius + 1) as u32;
    let at = |i: isize| -> u32 {
        if i < 0 {
            0
        } else {
            line.get(i as usize).map_or(0, |&v| u32::from(v))
        }
    };
    let r = radius as isize;
    let mut sum: u32 = (-r..=r).map(at).sum();
    for i in 0..line.len() as isize {
        out(i as usize, ((sum + window / 2) / window) as u8);
        sum = sum + at(i + r + 1) - at(i - r);
    }
}

/// What a picture was changed by.
#[derive(PartialEq)]
struct AdjustedKey {
    picture: desk_model::Picture,
    alpha: Vec<desk_model::AlphaSeed>,
    kept: Option<desk_model::AlphaOutline>,
    adjust: desk_model::Adjustments,
    /// How many pixels along each side one of the copy stands for.
    shrunk: usize,
}

/// Whether a line of a width draws anything: a width of 0, negative or
/// not finite does not, and Cairo would take its dashes for an error.
fn drawn_width(width: f32) -> bool {
    width.is_finite() && width > 0.0
}

/// Whether a rectangle of a size draws anything: scaling into a side of 0
/// would leave Cairo in an error that stops the rest of the page.
fn drawn_rect(width: f32, height: f32) -> bool {
    drawn_width(width) && drawn_width(height)
}

/// Which way the nib of a chisel pen lies in the coordinates the context
/// draws in now, for it to lie as [`crate::brush::NIB`] on the page.
fn nib_here(cr: &Context) -> (f32, f32) {
    let m = cr.matrix();
    let (a, b, c, d) = (m.xx(), m.yx(), m.xy(), m.yy());
    let det = a * d - b * c;
    let (nx, ny) = (
        f64::from(crate::brush::NIB.0),
        f64::from(crate::brush::NIB.1),
    );
    if !(det.is_finite() && det.abs() > 1e-12) {
        return crate::brush::NIB;
    }
    // The inverse of the linear part of the matrix, applied to the nib.
    let x = (d * nx - c * ny) / det;
    let y = (-b * nx + a * ny) / det;
    (x as f32, y as f32)
}

/// The most dashes and gaps along one line. Past them, 10 m of a line of
/// 1.5 pt dashes, it is drawn solid: a file can ask for a line of any
/// length, and Cairo cuts the dashes far from the page too (S-032).
const MAX_DASHES: f64 = 20_000.0;

/// The dashes of a line `long` as Cairo takes them: none, a solid line, for
/// a pattern Cairo refuses, of a negative or infinite dash or all of 0,
/// which would put the context in an error for the rest of the page, and
/// for one with too many dashes along the line.
fn dash_pattern(dashes: &[f32], long: f64) -> Vec<f64> {
    let valid = dashes.iter().all(|d| d.is_finite() && *d >= 0.0);
    let once: f64 = dashes.iter().map(|&d| f64::from(d)).sum();
    if valid && once > 0.0 && long / once * dashes.len() as f64 <= MAX_DASHES {
        dashes.iter().map(|&d| f64::from(d)).collect()
    } else {
        Vec::new()
    }
}

/// Whether an item of the kinds that a table has by the thousands draws
/// nothing inside `sight`: its left, top, right and bottom.
fn out_of(sight: (f64, f64, f64, f64), item: &Item) -> bool {
    let around = |points: &mut dyn Iterator<Item = (f32, f32)>, room: f32| {
        points.fold(None, |box_: Option<[f32; 4]>, (x, y)| {
            let [x0, y0, x1, y1] = box_.unwrap_or([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
            Some([
                x0.min(x - room),
                y0.min(y - room),
                x1.max(x + room),
                y1.max(y + room),
            ])
        })
    };
    let drawn = match item {
        Item::Rect {
            x,
            y,
            width,
            height,
            ..
        }
        | Item::Clipped {
            rect: (x, y, width, height),
            ..
        } => around(&mut [(*x, *y), (x + width, y + height)].into_iter(), 0.0),
        // Miters reach ten times the width from the points at most.
        Item::Stroke { points, width, .. } => around(&mut points.iter().copied(), width * 10.0),
        // No glyph of a font reaches so far from its origin.
        Item::Glyphs {
            size,
            glyphs,
            outline,
            ..
        } => {
            let line = outline.map_or(0.0, |outline| outline.width * 10.0);
            around(&mut glyphs.iter().map(|g| (g.x, g.y)), size * 20.0 + line)
        }
        _ => None,
    };
    drawn.is_some_and(|[x0, y0, x1, y1]| {
        f64::from(x1) < sight.0
            || f64::from(y1) < sight.1
            || f64::from(x0) > sight.2
            || f64::from(y0) > sight.3
    })
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f64 {
    f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1))
}

/// How long a path is at most: its curves by the points that hold them.
fn path_length(path: &[PathOp]) -> f64 {
    let (mut start, mut at, mut long) = ((0.0, 0.0), (0.0, 0.0), 0.0);
    let mut go = |to: (f32, f32), at: &mut (f32, f32)| {
        long += distance(*at, to);
        *at = to;
    };
    for op in path {
        match *op {
            PathOp::Move(x, y) => (start, at) = ((x, y), (x, y)),
            PathOp::Line(x, y) => go((x, y), &mut at),
            PathOp::Curve(x1, y1, x2, y2, x, y) => {
                for to in [(x1, y1), (x2, y2), (x, y)] {
                    go(to, &mut at);
                }
            }
            PathOp::Close => go(start, &mut at),
        }
    }
    long
}

/// Paints a surface scaled into a rectangle.
fn paint_surface(
    cr: &Context,
    surface: &cairo::ImageSurface,
    (x, y, width, height): (f32, f32, f32, f32),
) -> Result<(), RenderError> {
    if !drawn_rect(width, height) {
        return Ok(());
    }
    cr.save()?;
    cr.translate(f64::from(x), f64::from(y));
    cr.scale(
        f64::from(width) / f64::from(surface.width().max(1)),
        f64::from(height) / f64::from(surface.height().max(1)),
    );
    cr.set_source_surface(surface, 0.0, 0.0)?;
    cr.source().set_filter(cairo::Filter::Good);
    if matches!(cr.target().type_(), cairo::SurfaceType::Image) {
        // An enlarged picture ends at its edge, and does not fade out
        // into what is around it. A PDF keeps the file of the picture,
        // and its reader draws the edge.
        cr.source().set_extend(cairo::Extend::Pad);
        cr.rectangle(
            0.0,
            0.0,
            f64::from(surface.width()),
            f64::from(surface.height()),
        );
        cr.fill()?;
    } else {
        cr.paint()?;
    }
    cr.restore()?;
    Ok(())
}

/// A copy of a picture with the regions that Instant Alpha clicked taken
/// out, and its colors adjusted (OBJ-06, OBJ-07).
pub fn adjusted_surface(
    source: &cairo::ImageSurface,
    alpha: &[desk_model::AlphaSeed],
    kept: Option<&desk_model::AlphaOutline>,
    adjust: desk_model::Adjustments,
) -> Result<cairo::ImageSurface, RenderError> {
    adjusted_pixels(source, alpha, kept, adjust, 1)
}

/// [`adjusted_surface`] for a copy whose pixels stand for `step` by `step` of
/// the picture. The sharpness and the grain take the pixels around, so on
/// the copy they count for less, as much as is seen of them when the whole
/// picture is adjusted and then made smaller (B-287).
fn adjusted_pixels(
    source: &cairo::ImageSurface,
    alpha: &[desk_model::AlphaSeed],
    kept: Option<&desk_model::AlphaOutline>,
    adjust: desk_model::Adjustments,
    step: usize,
) -> Result<cairo::ImageSurface, RenderError> {
    let (width, height) = (source.width(), source.height());
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    {
        let cr = Context::new(&surface)?;
        cr.set_source_surface(source, 0.0, 0.0)?;
        cr.paint()?;
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let (w, h) = (width as usize, height as usize);
    let seen = 1.0 / (step * step) as f32;
    {
        let mut data = surface
            .data()
            .map_err(|_| RenderError::Cairo(cairo::Error::SurfaceFinished))?;
        let keep = if alpha.is_empty() {
            Vec::new()
        } else {
            let mut pixels: Vec<([f32; 3], f32)> = Vec::with_capacity(w * h);
            for row in 0..h {
                pixels.extend(
                    data[row * stride..][..w * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(straight),
                );
            }
            instant_alpha(&pixels, w, h, alpha)
        };
        if !keep.is_empty() || adjust.changes_colors() {
            by_rows(&mut data, stride, |y, row| {
                for (x, pixel) in row[..w * 4].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (rgb, a) = straight(pixel);
                    let a = a * keep.get(y * w + x).copied().unwrap_or(1.0);
                    let rgb = if adjust.changes_colors() {
                        adjust.apply(rgb)
                    } else {
                        rgb
                    };
                    let byte = |v: f32| (v.clamp(0.0, 1.0) * a * 255.0).round() as u8;
                    let [r, g, b] = rgb.map(byte);
                    *pixel = [b, g, r, (a * 255.0).round() as u8];
                }
            });
        }
        if adjust.denoise > 0 {
            smooth_grain(&mut data, (w, h), stride, adjust.denoise, seen);
        }
        if adjust.sharpness != 0 {
            sharpen(&mut data, (w, h), stride, adjust.sharpness, seen);
        }
    }
    surface.mark_dirty();
    match kept {
        Some(kept) => keep_inside(&surface, kept),
        None => Ok(surface),
    }
}

/// The straight color and the opacity of a pixel, from premultiplied BGRA
/// as Cairo keeps it in memory on little-endian machines.
fn straight(p: &[u8; 4]) -> ([f32; 3], f32) {
    let a = f32::from(p[3]) / 255.0;
    let rgb = if a > 0.0 {
        [p[2], p[1], p[0]].map(|v| (f32::from(v) / 255.0 / a).min(1.0))
    } else {
        [0.0; 3]
    };
    (rgb, a)
}

/// Runs `change` on each row of the pixels, with its number, on all the
/// processors.
fn by_rows(data: &mut [u8], stride: usize, change: impl Fn(usize, &mut [u8]) + Sync) {
    let rows = data.len() / stride.max(1);
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let band = rows.div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        for (at, part) in data.chunks_mut((band * stride).max(1)).enumerate() {
            let change = &change;
            scope.spawn(move || {
                for (y, row) in part.chunks_exact_mut(stride.max(1)).enumerate() {
                    change(at * band + y, row);
                }
            });
        }
    });
}

/// A copy of a picture with the mean of each `step` by `step` pixels.
fn mean_of_steps(
    source: &cairo::ImageSurface,
    step: usize,
) -> Result<cairo::ImageSurface, RenderError> {
    let finished = || RenderError::Cairo(cairo::Error::SurfaceFinished);
    let small = |side: i32| (side as usize).div_ceil(step).max(1) as i32;
    let (width, height) = (source.width() as usize, source.height() as usize);
    let format = cairo::Format::ARgb32;
    let mut out =
        cairo::ImageSurface::create(format, small(source.width()), small(source.height()))?;
    let stride = out.stride() as usize;
    // A picture without opacity leaves the fourth byte of its pixels unset.
    let opaque = source.format() == cairo::Format::Rgb24;
    let source_stride = source.stride() as usize;
    let mut data = out.data().map_err(|_| finished())?;
    source
        .with_data(|pixels| {
            by_rows(&mut data, stride, |y, row| {
                let rows = y * step..((y + 1) * step).min(height);
                for (x, mean) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (from, to) = (x * step, ((x + 1) * step).min(width));
                    let (mut sums, mut count) = ([0u32; 4], 0u32);
                    for line in rows.clone() {
                        let line = pixels.get(line * source_stride..).unwrap_or_default();
                        for pixel in line
                            .get(from * 4..to * 4)
                            .unwrap_or_default()
                            .as_chunks::<4>()
                            .0
                        {
                            for (sum, v) in sums.iter_mut().zip(pixel) {
                                *sum += u32::from(*v);
                            }
                            count += 1;
                        }
                    }
                    *mean = sums.map(|sum| ((sum + count / 2) / count.max(1)) as u8);
                    if opaque {
                        mean[3] = 255;
                    }
                }
            });
        })
        .map_err(|_| finished())?;
    drop(data);
    out.mark_dirty();
    Ok(out)
}

/// Smooths the grain of premultiplied pixels: each becomes the mean of
/// those around it that are close to it, so that an edge stays (OBJ-07).
/// `seen` is how much of the change is seen, from 0 to 1.
fn smooth_grain(data: &mut [u8], (w, h): (usize, usize), stride: usize, denoise: u8, seen: f32) {
    const REACH: usize = 2;
    let near = 6 + i32::from(denoise.min(100)) * 42 / 100;
    let source = data.to_vec();
    let row = |y: usize| source.get(y * stride..).and_then(|r| r.get(..w * 4));
    by_rows(data, stride, |y, out| {
        let rows: Vec<&[[u8; 4]]> = (y.saturating_sub(REACH)..(y + REACH + 1).min(h))
            .filter_map(row)
            .map(|r| r.as_chunks::<4>().0)
            .collect();
        let Some(own) = row(y).map(|r| r.as_chunks::<4>().0) else {
            return;
        };
        for (x, (pixel, out)) in own.iter().zip(out.as_chunks_mut::<4>().0).enumerate() {
            let own = pixel.map(i32::from);
            let (mut sums, mut count) = ([0i32; 4], 0i32);
            for row in &rows {
                let around = row.get(x.saturating_sub(REACH)..(x + REACH + 1).min(w));
                for other in around.unwrap_or_default() {
                    let other = other.map(i32::from);
                    let close = (0..4).all(|c| (other[c] - own[c]).abs() <= near);
                    if close {
                        for (sum, v) in sums.iter_mut().zip(other) {
                            *sum += v;
                        }
                        count += 1;
                    }
                }
            }
            // The pixel itself is always close.
            let count = count.max(1) as f32;
            *out = std::array::from_fn(|c| {
                let own = own[c] as f32;
                (own + (sums[c] as f32 / count - own) * seen).round() as u8
            });
        }
    });
}

/// Sharpens premultiplied pixels by the difference from the mean of their
/// neighbors, or softens them toward it below zero (W110). `seen` is how
/// much of the change is seen, from 0 to 1.
fn sharpen(data: &mut [u8], (w, h): (usize, usize), stride: usize, sharpness: i8, seen: f32) {
    let amount = f32::from(sharpness) / 100.0 * if sharpness > 0 { 1.5 } else { 1.0 } * seen;
    let source = data.to_vec();
    // Premultiplied ARGB in a word of the machine's order.
    let word = |x: usize, y: usize| {
        source
            .get(y * stride + x * 4..)
            .and_then(|p| p.get(..4))
            .map_or(0, |p| u32::from_ne_bytes([p[0], p[1], p[2], p[3]]))
    };
    let channel = |word: u32, shift: u32| ((word >> shift) & 0xFF) as f32;
    by_rows(data, stride, |y, row| {
        for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().take(w).enumerate() {
            let own = word(x, y);
            let alpha = channel(own, 24);
            let mut out = own & 0xFF00_0000;
            for shift in [16, 8, 0] {
                let mut sum = 0.0;
                let mut count = 0.0;
                for ny in y.saturating_sub(1)..(y + 2).min(h) {
                    for nx in x.saturating_sub(1)..(x + 2).min(w) {
                        sum += channel(word(nx, ny), shift);
                        count += 1.0;
                    }
                }
                let value = channel(own, shift);
                // Premultiplied: no channel above its opacity.
                let sharp = (value + amount * (value - sum / count))
                    .round()
                    .clamp(0.0, alpha);
                out |= (sharp as u32) << shift;
            }
            *p = out.to_ne_bytes();
        }
    });
}

/// The histogram of a picture with the colors of `adjust` applied, from
/// at most about a quarter of a million of its pixels: as it is for the
/// levels, and as the other adjustments leave it for Enhance (W110).
pub fn histogram(
    picture: &desk_model::Picture,
    adjust: desk_model::Adjustments,
) -> Option<desk_model::Histogram> {
    let mut surface = picture_surface(picture)?;
    let (w, h) = (surface.width() as usize, surface.height() as usize);
    let stride = surface.stride() as usize;
    let step = ((w * h) as f64 / 262_144.0).sqrt().ceil().max(1.0) as usize;
    let data = surface.data().ok()?;
    let mut histogram = desk_model::Histogram::default();
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let p = data.get(y * stride + x * 4..)?.get(..4)?;
            // Premultiplied BGRA in a word of the machine's order.
            let word = u32::from_ne_bytes([p[0], p[1], p[2], p[3]]);
            let a = word >> 24;
            if a == 0 {
                continue;
            }
            let straight = |shift: u32| (((word >> shift) & 0xFF) * 255 / a).min(255) as u8;
            let rgb = [straight(16), straight(8), straight(0)];
            if adjust.changes_colors() {
                let adjusted = adjust.apply(rgb.map(|v| f32::from(v) / 255.0));
                histogram.add(adjusted.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8));
            } else {
                histogram.add(rgb);
            }
        }
    }
    Some(histogram)
}

/// The part of a picture inside the polygons that Instant Alpha keeps, by
/// the even-odd rule, as Pages saves it (OBJ-06).
fn keep_inside(
    surface: &cairo::ImageSurface,
    kept: &desk_model::AlphaOutline,
) -> Result<cairo::ImageSurface, RenderError> {
    let (width, height) = (surface.width(), surface.height());
    let out = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
    {
        let cr = Context::new(&out)?;
        let scale = f64::from(desk_model::POLYGON_SCALE);
        let (sx, sy) = (f64::from(width) / scale, f64::from(height) / scale);
        for polygon in kept.iter() {
            for (i, &(x, y)) in polygon.iter().enumerate() {
                let (x, y) = (f64::from(x) * sx, f64::from(y) * sy);
                if i == 0 {
                    cr.move_to(x, y);
                } else {
                    cr.line_to(x, y);
                }
            }
            cr.close_path();
        }
        cr.set_fill_rule(cairo::FillRule::EvenOdd);
        cr.clip();
        cr.set_source_surface(surface, 0.0, 0.0)?;
        cr.paint()?;
    }
    Ok(out)
}

/// How much of each pixel Instant Alpha keeps, from 0 to 1: each click
/// takes out the pixels joined to it whose colors stay near the one under
/// it, and fades the pixels just past them.
fn instant_alpha(
    pixels: &[([f32; 3], f32)],
    width: usize,
    height: usize,
    seeds: &[desk_model::AlphaSeed],
) -> Vec<f32> {
    let mut keep = vec![1.0f32; pixels.len()];
    if width == 0 || height == 0 {
        return keep;
    }
    let scale = f32::from(desk_model::AlphaSeed::SCALE);
    let mut seen = vec![false; pixels.len()];
    let mut stack = Vec::new();
    for seed in seeds {
        let x = ((f32::from(seed.x) / scale * width as f32) as usize).min(width - 1);
        let y = ((f32::from(seed.y) / scale * height as f32) as usize).min(height - 1);
        let (color, _) = pixels[y * width + x];
        let tolerance = f32::from(seed.tolerance.min(100)) / 100.0;
        // How far past the tolerance a color still fades.
        let edge = 0.04;
        let distance = |i: usize| {
            let (c, _) = pixels[i];
            ((c[0] - color[0]).powi(2) + (c[1] - color[1]).powi(2) + (c[2] - color[2]).powi(2))
                .sqrt()
                / 3f32.sqrt()
        };
        seen.iter_mut().for_each(|s| *s = false);
        stack.clear();
        stack.push(y * width + x);
        seen[y * width + x] = true;
        while let Some(i) = stack.pop() {
            let d = distance(i);
            if d > tolerance {
                // Just past the region: faded, and not gone through.
                if d < tolerance + edge {
                    keep[i] = keep[i].min((d - tolerance) / edge);
                }
                continue;
            }
            keep[i] = 0.0;
            let (px, py) = (i % width, i / width);
            let mut visit = |j: usize| {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if px > 0 {
                visit(i - 1);
            }
            if px + 1 < width {
                visit(i + 1);
            }
            if py > 0 {
                visit(i - width);
            }
            if py + 1 < height {
                visit(i + width);
            }
        }
    }
    keep
}

fn set_paint(cr: &Context, paint: &Paint) -> Result<(), RenderError> {
    match paint.clone() {
        Paint::Color(color) => set_color(cr, color),
        // The painter sets a picture, from its surfaces.
        Paint::Image { .. } => {}
        Paint::Linear { start, end, stops } => {
            let gradient = cairo::LinearGradient::new(
                f64::from(start.0),
                f64::from(start.1),
                f64::from(end.0),
                f64::from(end.1),
            );
            add_stops(&gradient, &stops);
            cr.set_source(&gradient)?;
        }
        Paint::Radial {
            center,
            radius,
            stops,
        } => {
            let (cx, cy) = (f64::from(center.0), f64::from(center.1));
            let gradient = cairo::RadialGradient::new(cx, cy, 0.0, cx, cy, f64::from(radius));
            add_stops(&gradient, &stops);
            cr.set_source(&gradient)?;
        }
    }
    Ok(())
}

/// Adds a path to the current one of a context.
fn trace(cr: &Context, path: &[PathOp]) {
    for op in path {
        match *op {
            PathOp::Move(x, y) => cr.move_to(f64::from(x), f64::from(y)),
            PathOp::Line(x, y) => cr.line_to(f64::from(x), f64::from(y)),
            PathOp::Curve(x1, y1, x2, y2, x, y) => cr.curve_to(
                f64::from(x1),
                f64::from(y1),
                f64::from(x2),
                f64::from(y2),
                f64::from(x),
                f64::from(y),
            ),
            PathOp::Close => cr.close_path(),
        }
    }
}

fn add_stops(gradient: &cairo::Gradient, stops: &[(f32, Rgba)]) {
    for &(at, color) in stops {
        gradient.add_color_stop_rgba(
            f64::from(at.clamp(0.0, 1.0)),
            f64::from(color.r) / 255.0,
            f64::from(color.g) / 255.0,
            f64::from(color.b) / 255.0,
            f64::from(color.a) / 255.0,
        );
    }
}

fn set_color(cr: &Context, color: Rgba) {
    cr.set_source_rgba(
        f64::from(color.r) / 255.0,
        f64::from(color.g) / 255.0,
        f64::from(color.b) / 255.0,
        f64::from(color.a) / 255.0,
    );
}

/// A picture made smaller for its place, as Reduce File Size does
/// (OBJ-05): only the part that its mask shows, at two pixels a point of
/// its frame, and never larger than it was. `mask` is where the whole
/// picture lies from the top left corner of a frame of `size`, in points.
/// None when it would not be smaller.
pub fn reduced_picture(
    picture: &desk_model::Picture,
    mask: Option<desk_model::Frame>,
    size: (f64, f64),
) -> Option<desk_model::Picture> {
    // A PDF or an SVG stays as it is, which is as sharp and about as
    // small.
    if picture.format().is_vector() {
        return None;
    }
    let source = picture_surface(picture)?;
    let (pw, ph) = (f64::from(source.width()), f64::from(source.height()));
    let (fw, fh) = size;
    if fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    // Where the whole picture lies, in points from the corner of the frame.
    let (mx, my, mw, mh) = mask.map_or((0.0, 0.0, fw, fh), |m| {
        (m.x.to_pt(), m.y.to_pt(), m.width.to_pt(), m.height.to_pt())
    });
    if mw <= 0.0 || mh <= 0.0 {
        return None;
    }
    // The pixels of the picture that the frame shows, and as many as it
    // needs.
    let (shown_w, shown_h) = (fw / mw * pw, fh / mh * ph);
    let width = (fw * 2.0).min(shown_w).ceil().max(1.0) as i32;
    let height = (fh * 2.0).min(shown_h).ceil().max(1.0) as i32;
    if f64::from(width) * f64::from(height) >= pw * ph * 0.95 {
        return None;
    }
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    {
        let cr = Context::new(&surface).ok()?;
        cr.scale(f64::from(width) / fw, f64::from(height) / fh);
        cr.translate(mx, my);
        cr.scale(mw / pw, mh / ph);
        cr.set_source_surface(&source, 0.0, 0.0).ok()?;
        cr.source().set_filter(cairo::Filter::Best);
        cr.paint().ok()?;
    }
    let mut png = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    // A photograph in JPEG can be smaller than the fewer pixels in PNG.
    if png.len() >= picture.data().len() {
        return None;
    }
    let mut reduced = desk_model::Picture::from_png(png)?;
    reduced.name = picture.name.clone();
    Some(reduced)
}

/// The largest side of a PDF drawn as pixels, in pixels.
const MAX_DECODED_SIDE: f64 = 8192.0;

/// The most pixels of a picture decoded to draw: those of a square of
/// 8192, in any shape, with no side over the 32767 that Cairo takes.
const MAX_DECODED_PIXELS: u64 = 8192 * 8192;
const MAX_SURFACE_SIDE: u32 = 32767;

/// Whether a picture is small enough to decode, by the size its header
/// declares.
fn decodable(picture: &desk_model::Picture) -> bool {
    let (w, h) = (picture.width(), picture.height());
    w.max(h) <= MAX_SURFACE_SIDE && u64::from(w) * u64::from(h) <= MAX_DECODED_PIXELS
}

/// The most bytes of pixels that the decoded pictures, and those adjusted,
/// keep between paints.
const MAX_CACHED_BYTES: usize = 512 << 20;

/// Leaves out the surfaces kept that were used least lately, until there
/// are at most `count` and room for `adding` more bytes within
/// [`MAX_CACHED_BYTES`]: the pictures of the page painted stay, and are not
/// decoded again at each paint.
fn evict<K>(kept: &mut Vec<(K, cairo::ImageSurface)>, count: usize, adding: usize) {
    let mut held: usize = kept.iter().map(|(_, s)| surface_bytes(s)).sum();
    let mut drop = 0;
    while drop < kept.len() && (kept.len() - drop > count || held + adding > MAX_CACHED_BYTES) {
        held -= kept.get(drop).map_or(0, |(_, s)| surface_bytes(s));
        drop += 1;
    }
    kept.drain(..drop);
}

/// The surface kept at `at`, moved last as the newest used, so that the
/// pictures painted again are the last to be left out.
fn used<K>(kept: &mut Vec<(K, cairo::ImageSurface)>, at: usize) -> cairo::ImageSurface {
    let entry = kept.remove(at);
    let surface = entry.1.clone();
    kept.push(entry);
    surface
}

/// The picture of a 3D scene, drawn by `desk-3d`, as a surface of Cairo.
fn model_surface(
    scene: &desk_3d::Scene,
    view: desk_3d::View,
    seconds: Option<f32>,
    width: u32,
    height: u32,
) -> Option<cairo::ImageSurface> {
    let rgba = match seconds {
        Some(t) => desk_3d::render_at(scene, view, t, width, height)?,
        None => desk_3d::render(scene, view, width, height)?,
    };
    let mut surface = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        i32::try_from(width).ok()?,
        i32::try_from(height).ok()?,
    )
    .ok()?;
    let stride = usize::try_from(surface.stride()).ok()?;
    {
        let mut out = surface.data().ok()?;
        for (row, pixels) in rgba.chunks_exact(width as usize * 4).enumerate() {
            let Some(line) = out.get_mut(row * stride..row * stride + width as usize * 4) else {
                break;
            };
            // Premultiplied both, but Cairo keeps a pixel as one word of
            // alpha, red, green and blue, in the order of the machine.
            let pixels = pixels.as_chunks::<4>().0;
            for (to, &[r, g, b, a]) in line.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
                let word =
                    u32::from(a) << 24 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
                *to = word.to_ne_bytes();
            }
        }
    }
    surface.mark_dirty();
    Some(surface)
}

/// The bytes of the pixels of a surface.
fn surface_bytes(surface: &cairo::ImageSurface) -> usize {
    usize::try_from(surface.stride()).unwrap_or(0) * usize::try_from(surface.height()).unwrap_or(0)
}

/// The pixels of a picture, to draw: PNG, JPEG and HEIC decoded, and the
/// first page of a PDF or an SVG drawn at two pixels a point.
pub fn picture_surface(picture: &desk_model::Picture) -> Option<cairo::ImageSurface> {
    use desk_model::PictureFormat;
    match picture.format() {
        // A PNG or JPEG of a few bytes may declare billions of pixels,
        // which would be allocated and filled: its size, from its header,
        // is checked first. A tall screenshot keeps its pixels.
        PictureFormat::Png => decodable(picture)
            .then(|| {
                cairo::ImageSurface::create_from_png(&mut std::io::Cursor::new(picture.data())).ok()
            })
            .flatten(),
        PictureFormat::Jpeg if !decodable(picture) => None,
        PictureFormat::Jpeg => jpeg_surface(picture.shared_data()),
        PictureFormat::Pdf | PictureFormat::Svg => {
            let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
            let scale = 2.0f64.min(MAX_DECODED_SIDE / w.max(h)).max(1e-3);
            let width = (w * scale).ceil().max(1.0) as i32;
            let height = (h * scale).ceil().max(1.0) as i32;
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
            {
                let cr = Context::new(&surface).ok()?;
                if picture.format() == PictureFormat::Svg {
                    use librsvg_rebind::prelude::*;
                    svg_handle(picture.data())?
                        .render_document(
                            &cr,
                            &librsvg_rebind::Rectangle::new(0.0, 0.0, w * scale, h * scale),
                        )
                        .ok()?;
                } else {
                    cr.scale(scale, scale);
                    pdf_page(picture.data())?.render(&cr);
                }
            }
            surface.flush();
            Some(surface)
        }
        PictureFormat::Heic if !decodable(picture) => None,
        PictureFormat::Heic => heic_surface(picture.data()),
    }
}

/// An SVG file read by librsvg, which loads nothing from outside it: it
/// has no place to resolve relative references against (W108).
fn svg_handle(data: &[u8]) -> Option<librsvg_rebind::Handle> {
    librsvg_rebind::Handle::from_data(data).ok()
}

/// The size of an SVG file, in pixels of 96 to the inch: that it
/// declares, or that of its view box, or none when it declares neither
/// (W108).
pub fn svg_size(data: &[u8]) -> Option<(f64, f64)> {
    use librsvg_rebind::prelude::*;
    let handle = svg_handle(data)?;
    let (width, height) = handle.intrinsic_size_in_pixels().or_else(|| {
        let (_, _, view) = handle.intrinsic_dimensions();
        view.map(|v| (v.width(), v.height()))
    })?;
    (width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0)
        .then_some((width, height))
}

/// Draws an SVG file into a rectangle, as lines and text, so that it
/// stays sharp on screen and in a PDF (W108).
fn paint_svg(
    cr: &Context,
    handle: &librsvg_rebind::Handle,
    picture: &desk_model::Picture,
    (x, y, width, height): (f32, f32, f32, f32),
) -> Result<(), RenderError> {
    use librsvg_rebind::prelude::*;
    cr.save()?;
    cr.rectangle(
        f64::from(x),
        f64::from(y),
        f64::from(width),
        f64::from(height),
    );
    cr.clip();
    // The picture is stretched to the frame, as a PDF or the pixels of a
    // picture are, whatever its own aspect.
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    cr.translate(f64::from(x), f64::from(y));
    cr.scale(f64::from(width) / w, f64::from(height) / h);
    // A drawing that librsvg cannot finish leaves what it drew.
    let _ = handle.render_document(cr, &librsvg_rebind::Rectangle::new(0.0, 0.0, w, h));
    cr.restore()?;
    Ok(())
}

/// The size of a HEIC file in pixels, with its turns, as libheif reads
/// it (W108).
pub fn heic_size(data: &[u8]) -> Option<(u32, u32)> {
    let context = libheif_rs::HeifContext::read_from_bytes(data).ok()?;
    let handle = context.primary_image_handle().ok()?;
    let (width, height) = (handle.width(), handle.height());
    (width > 0 && height > 0).then_some((width, height))
}

/// The pixels of a HEIC file, decoded by libheif with its turns and
/// mirrors, within the limits of the pixels decoded (W108).
fn heic_surface(data: &[u8]) -> Option<cairo::ImageSurface> {
    use libheif_rs::{ColorSpace, HeifContext, LibHeif, RgbChroma};
    let context = HeifContext::read_from_bytes(data).ok()?;
    let handle = context.primary_image_handle().ok()?;
    let (width, height) = (handle.width(), handle.height());
    if width == 0
        || height == 0
        || width.max(height) > MAX_SURFACE_SIDE
        || u64::from(width) * u64::from(height) > MAX_DECODED_PIXELS
    {
        return None;
    }
    let image = LibHeif::new()
        .decode(&handle, ColorSpace::Rgb(RgbChroma::Rgba), None)
        .ok()?;
    let planes = image.planes();
    let plane = planes.interleaved?;
    let (w, h) = (plane.width as usize, plane.height as usize);
    if w == 0 || h == 0 || w > MAX_SURFACE_SIDE as usize || h > MAX_SURFACE_SIDE as usize {
        return None;
    }
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, w as i32, h as i32).ok()?;
    let stride = surface.stride() as usize;
    {
        let mut out = surface.data().ok()?;
        for row in 0..h {
            let from = plane.data.get(row * plane.stride..)?.get(..w * 4)?;
            let to = out.get_mut(row * stride..)?.get_mut(..w * 4)?;
            for (rgba, out) in from
                .as_chunks::<4>()
                .0
                .iter()
                .zip(to.as_chunks_mut::<4>().0.iter_mut())
            {
                // Premultiplied ARGB in a word of the machine's order.
                let a = u32::from(rgba[3]);
                let pre = |c: u8| (u32::from(c) * a + 127) / 255;
                let word = (a << 24) | (pre(rgba[0]) << 16) | (pre(rgba[1]) << 8) | pre(rgba[2]);
                *out = word.to_ne_bytes();
            }
        }
    }
    surface.mark_dirty();
    Some(surface)
}

/// The first page of a PDF.
fn pdf_page(data: &[u8]) -> Option<poppler::Page> {
    let bytes = cairo::glib::Bytes::from(data);
    let document = poppler::Document::from_bytes(&bytes, None).ok()?;
    document.page(0)
}

/// The size of the first page of a PDF, in points.
pub fn pdf_size(data: &[u8]) -> Option<(f64, f64)> {
    let (width, height) = pdf_page(data)?.size();
    (width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0)
        .then_some((width, height))
}

/// Draws the first page of a PDF into a rectangle, as lines and text, so
/// that it stays sharp on screen and in a PDF.
fn paint_pdf(
    cr: &Context,
    page: &poppler::Page,
    (x, y, width, height): (f32, f32, f32, f32),
) -> Result<(), RenderError> {
    let (pw, ph) = page.size();
    if !(pw > 0.0 && ph > 0.0 && drawn_rect(width, height)) {
        return Ok(());
    }
    cr.save()?;
    cr.rectangle(
        f64::from(x),
        f64::from(y),
        f64::from(width),
        f64::from(height),
    );
    cr.clip();
    cr.translate(f64::from(x), f64::from(y));
    cr.scale(f64::from(width) / pw, f64::from(height) / ph);
    page.render(cr);
    cr.restore()?;
    Ok(())
}

/// The pixels of a JPEG file, with the file kept on the surface so that a
/// PDF embeds it as it is.
fn jpeg_surface(data: std::sync::Arc<[u8]>) -> Option<cairo::ImageSurface> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .set_max_width(MAX_SURFACE_SIDE as usize)
        .set_max_height(MAX_SURFACE_SIDE as usize);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(&data[..]), options);
    // The size the decoder reads, which may not be the one the model read
    // for the picture: bounded before the pixels are allocated.
    decoder.decode_headers().ok()?;
    let info = decoder.info()?;
    let (width, height) = (usize::from(info.width), usize::from(info.height));
    if (width as u64) * (height as u64) > MAX_DECODED_PIXELS {
        return None;
    }
    let pixels = decoder.decode().ok()?;
    if width == 0 || height == 0 || pixels.len() < width * height * 3 {
        return None;
    }
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::Rgb24, width as i32, height as i32).ok()?;
    let stride = surface.stride() as usize;
    {
        let mut out = surface.data().ok()?;
        for row in 0..height {
            for (x, rgb) in pixels[row * width * 3..][..width * 3]
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
            {
                // BGRX in memory on little-endian machines.
                let at = row * stride + x * 4;
                out[at] = rgb[2];
                out[at + 1] = rgb[1];
                out[at + 2] = rgb[0];
                out[at + 3] = 255;
            }
        }
    }
    surface.mark_dirty();
    // Cairo writes the JPEG itself into a PDF, rather than its pixels.
    let _ = surface.set_mime_data("image/jpeg", data);
    Some(surface)
}

/// Encrypts a PDF with a password to open it (W173, EXP-08): AES-256 as
/// PDF 2.0 has it (V5, R6), which current readers open. The
/// same password owns it, with every permission, as Pages does.
pub fn encrypt_pdf(pdf: &[u8], password: &str) -> Result<Vec<u8>, RenderError> {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};
    let error = |e: lopdf::Error| RenderError::Encrypt(e.to_string());
    let mut document = lopdf::Document::load_mem(pdf).map_err(error)?;
    // AES-256 (revision 6) is of PDF 2.0, and of the extension level 8 of
    // Adobe to PDF 1.7, which the catalog names for readers of 1.7.
    document.version = "1.7".into();
    let mut adbe = lopdf::Dictionary::new();
    adbe.set("BaseVersion", lopdf::Object::Name(b"1.7".to_vec()));
    adbe.set("ExtensionLevel", 8);
    let mut extensions = lopdf::Dictionary::new();
    extensions.set("ADBE", adbe);
    document
        .catalog_mut()
        .map_err(error)?
        .set("Extensions", extensions);
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| RenderError::Encrypt(e.to_string()))?;
    let filter: std::sync::Arc<dyn CryptFilter> = std::sync::Arc::new(Aes256CryptFilter);
    let version = EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: std::collections::BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: Permissions::all(),
    };
    let state =
        EncryptionState::try_from(version).map_err(|e| RenderError::Encrypt(e.to_string()))?;
    document.encrypt(&state).map_err(error)?;
    let mut out = Vec::new();
    document
        .save_to(&mut out)
        .map_err(|e| RenderError::Encrypt(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    /// The CRC of a PNG chunk.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// A JPEG of 8 by 8 pixels, made for the test.
    const SMALL_JPEG: &str = concat!(
        "ffd8ffe000104a46494600010100000100010000ffdb004300100b0c0e0c0a10",
        "0e0d0e1211101318281a181616183123251d283a333d3c3933383740485c4e40",
        "4457453738506d51575f626768673e4d71797064785c656763ffdb0043011112",
        "121815182f1a1a2f634238426363636363636363636363636363636363636363",
        "636363636363636363636363636363636363636363636363636363636363ffc0",
        "0011080008000803012200021101031101ffc400150001010000000000000000",
        "0000000000000002ffc40014100100000000000000000000000000000000ffc4",
        "0014010100000000000000000000000000000005ffc400141101000000000000",
        "00000000000000000000ffda000c03010002110311003f009005997fffd9",
    );

    #[test]
    fn obj_01_an_enlarged_picture_ends_at_its_edge() {
        let solid = |side: i32| {
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, side, side).unwrap();
            let cr = Context::new(&surface).unwrap();
            cr.set_source_rgb(0.0, 0.0, 0.0);
            cr.paint().unwrap();
            surface
        };
        let mut page = cairo::ImageSurface::create(cairo::Format::ARgb32, 60, 60).unwrap();
        {
            let cr = Context::new(&page).unwrap();
            paint_surface(&cr, &solid(2), (10.0, 10.0, 40.0, 40.0)).unwrap();
        }
        let stride = page.stride() as usize;
        let data = page.data().unwrap();
        let opacity = |x: usize| data[30 * stride + x * 4 + 3];
        assert_eq!([9, 10, 30, 49, 50].map(opacity), [0, 255, 255, 255, 0]);
    }

    /// TAB-22: on a screen, a photo that fills many cells is made small once,
    /// and looks the same.
    #[test]
    fn tab_22_a_photo_that_fills_many_cells_is_made_small_once() {
        let photo = cairo::ImageSurface::create(cairo::Format::ARgb32, 1200, 800).unwrap();
        let cr = Context::new(&photo).unwrap();
        let shade = cairo::LinearGradient::new(0.0, 0.0, 1200.0, 800.0);
        shade.add_color_stop_rgb(0.0, 1.0, 0.2, 0.0);
        shade.add_color_stop_rgb(1.0, 0.0, 0.4, 1.0);
        cr.set_source(&shade).unwrap();
        cr.paint().unwrap();
        let mut png = Vec::new();
        photo.write_to_png(&mut png).unwrap();
        let picture = desk_model::Picture::from_png(png).unwrap();
        let items: Vec<Item> = (0..10)
            .map(|n| {
                let (x, y) = (60.0 * (n % 5) as f32, 40.0 * (n / 5) as f32);
                Item::Path {
                    path: vec![
                        PathOp::Move(x, y),
                        PathOp::Line(x + 60.0, y),
                        PathOp::Line(x + 60.0, y + 40.0),
                        PathOp::Line(x, y + 40.0),
                        PathOp::Close,
                    ],
                    fill: Some(Paint::Image {
                        picture: picture.clone(),
                        rect: (x, y, 60.0, 40.0),
                        tile: false,
                        tint: None,
                    }),
                    stroke: None,
                }
            })
            .collect();
        let drawn = |screen: Option<f64>| {
            let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 600, 160).unwrap();
            let mut painter = Painter::new().unwrap();
            painter.set_screen(screen);
            {
                let cr = Context::new(&surface).unwrap();
                cr.scale(2.0, 2.0);
                painter.paint_items(&cr, &items).unwrap();
            }
            (surface.data().unwrap().to_vec(), painter.reduced.len())
        };
        let ((whole, none), (small, one)) = (drawn(None), drawn(Some(1.0)));
        assert_eq!((none, one), (0, 1));
        let far = whole.iter().zip(&small).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(far.unwrap() <= 4, "{far:?}");
    }

    #[test]
    fn the_pictures_used_least_lately_are_left_out_first() {
        // Second review of RV batch 4: a picture painted again was left out
        // as the oldest, and decoded again at the next paint.
        let surface = || cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
        let mut kept: Vec<(u8, cairo::ImageSurface)> = (0..3).map(|k| (k, surface())).collect();
        used(&mut kept, 0);
        evict(&mut kept, 2, 4);
        let keys: Vec<u8> = kept.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, [2, 0]);
    }

    #[test]
    fn a_jpeg_is_bounded_by_the_size_its_decoder_reads() {
        // Second review of RV batch 4: the size checked was the one the
        // model read for the picture, and the decoder took up to 32767 a
        // side from the frame it reads.
        let mut bytes: Vec<u8> = (0..SMALL_JPEG.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&SMALL_JPEG[i..i + 2], 16).unwrap())
            .collect();
        assert!(jpeg_surface(bytes.clone().into()).is_some());
        let frame = bytes.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        // 30000 by 30000.
        bytes.splice(frame + 5..frame + 9, [0x75, 0x30, 0x75, 0x30]);
        assert!(jpeg_surface(bytes.into()).is_none());
    }

    #[test]
    fn the_shadow_of_huge_text_or_a_huge_blur_is_bounded() {
        // Review RV, batch 4: text at 8000 points made a mask of a
        // gigabyte, and a blur of 5000 points one too large for Cairo,
        // whose error left the rest of the page undrawn.
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 100, 100).unwrap();
        let cr = Context::new(&surface).unwrap();
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        let glyphs = [cairo::Glyph::new(36, 10.0, 50.0)];
        let black = Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        cr.set_font_size(12.0);
        assert!(paint_shadow(&cr, &glyphs, black, (1.0, 1.0), 5000.0).is_ok());
        cr.set_font_size(8000.0);
        let started = std::time::Instant::now();
        assert!(paint_shadow(&cr, &glyphs, black, (1.0, 1.0), 1.0).is_ok());
        assert!(started.elapsed().as_secs() < 5);
        assert_eq!(cr.status(), Ok(()));
    }

    #[test]
    fn a_line_with_too_many_dashes_is_solid() {
        // S-032: a line as long as a file asks for, most of it out of the
        // page, has a limit of dashes.
        let square = |side: f32| {
            [
                PathOp::Move(5.0, 5.0),
                PathOp::Line(5.0 + side, 5.0),
                PathOp::Line(5.0 + side, 5.0 + side),
                PathOp::Line(5.0, 5.0 + side),
                PathOp::Close,
            ]
        };
        assert_eq!(path_length(&square(100.0)), 400.0);
        let dashed = |side: f32| dash_pattern(&[2.0, 1.0], path_length(&square(side)));
        assert_eq!(dashed(5_000.0), [2.0, 1.0]);
        assert!(dashed(10_000.0).is_empty());
        assert!(dashed(500_000.0).is_empty());
        let curve = [PathOp::Curve(0.0, 3.0, 4.0, 3.0, 4.0, 0.0)];
        assert_eq!(path_length(&curve), 10.0);
    }

    #[test]
    fn lines_and_pictures_of_no_size_leave_cairo_able_to_draw() {
        // Review RV, batch 4: the dashes of a line 0 wide, all of 0, and a
        // picture 0 wide put the context in an error for the rest of the
        // page, and made PDF export fail.
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 10, 10).unwrap();
        let cr = Context::new(&surface).unwrap();
        cr.set_dash(&dash_pattern(&[0.0, 0.0], 9.0), 0.0);
        cr.set_dash(&dash_pattern(&[3.0, -1.0], 9.0), 0.0);
        cr.set_dash(&dash_pattern(&[f32::NAN], 9.0), 0.0);
        assert_eq!(cr.status(), Ok(()));
        assert_eq!(dash_pattern(&[3.0, 1.0], 9.0), [3.0, 1.0]);
        assert!(!drawn_width(0.0) && !drawn_width(f32::NAN) && drawn_width(0.1));
        let picture = cairo::ImageSurface::create(cairo::Format::ARgb32, 2, 2).unwrap();
        paint_surface(&cr, &picture, (0.0, 0.0, 0.0, 5.0)).unwrap();
        assert_eq!(cr.status(), Ok(()));
    }

    #[test]
    fn a_png_that_declares_a_huge_size_is_not_decoded() {
        // Review RV, batch 4: a PNG of a few megabytes may declare 30000
        // pixels a side, which Cairo allocated, gigabytes, and filled.
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 2, 2).unwrap();
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        let small = desk_model::Picture::from_png(png.clone()).unwrap();
        assert!(picture_surface(&small).is_some());
        png[16..20].copy_from_slice(&30_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&30_000u32.to_be_bytes());
        let crc = crc32(&png[12..29]);
        png[29..33].copy_from_slice(&crc.to_be_bytes());
        let huge = desk_model::Picture::from_png(png.clone()).unwrap();
        assert_eq!(huge.width(), 30_000);
        assert!(picture_surface(&huge).is_none());
        // A tall screenshot is not refused for its height.
        let tall = cairo::ImageSurface::create(cairo::Format::ARgb32, 1200, 16_000).unwrap();
        let mut png = Vec::new();
        tall.write_to_png(&mut png).unwrap();
        let tall = desk_model::Picture::from_png(png).unwrap();
        assert!(decodable(&tall));
        assert!(picture_surface(&tall).is_some());
    }
}

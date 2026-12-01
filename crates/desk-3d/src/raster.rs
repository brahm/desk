// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A software renderer of scenes: the model turned as a [`View`] asks,
//! seen from the front without perspective, fitted to the picture, lit
//! from the upper left and drawn with a depth buffer, two samples a side
//! for each pixel to smooth its edges.
//!
//! Drawing on the CPU keeps the crate free of the GPU, so that a page
//! prints and exports the model as it shows it. The model is fitted by
//! the sphere around it, so that it keeps its size as it turns.

use crate::matrix::{Matrix, invert, normal, point};
use crate::{Mesh, Scene, Texture, zip_with};

/// How the model is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    /// The turn about the vertical axis, in degrees; a positive one
    /// brings the right side of the model to the front.
    pub yaw: f32,
    /// The turn about the horizontal axis, in degrees; a positive one
    /// brings the top of the model to the front.
    pub pitch: f32,
    /// The turn about the axis toward the viewer, in degrees, after the
    /// other two; a positive one brings the top of the model to the left,
    /// as Z-Axis of the 3D Object tab of Pages 15.4 turns it.
    pub roll: f32,
}

/// The longest side of a picture that [`render`] draws.
pub const MAX_SIDE: u32 = 8192;

/// The light, toward the viewer from the upper left.
const LIGHT: [f32; 3] = [-0.3, 0.5, 0.81];

/// Draws a scene turned as `view` says into a picture of `width` by
/// `height` pixels, as red, green, blue and alpha by rows from the top,
/// premultiplied; what the model does not cover is clear. None when a
/// side is 0 or longer than [`MAX_SIDE`].
pub fn render(scene: &Scene, view: View, width: u32, height: u32) -> Option<Vec<u8>> {
    draw_scene(scene, view, None, width, height)
}

/// Draws a scene as [`render`] does, with its parts where its
/// [`animation`](crate::Scene::animation) has them at a time, in seconds from
/// its start; a scene that does not move is drawn as it rests. The model
/// is fitted by the box around it at all times, so that it keeps its size
/// as it moves.
pub fn render_at(
    scene: &Scene,
    view: View,
    seconds: f32,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    draw_scene(scene, view, Some(seconds), width, height)
}

fn draw_scene(
    scene: &Scene,
    view: View,
    seconds: Option<f32>,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let samples = if u64::from(width) * u64::from(height) <= 4_000_000 {
        2
    } else {
        1
    };
    let (w, h) = (width as usize * samples, height as usize * samples);
    let mut target = Target {
        width: w,
        height: h,
        color: vec![[0.0; 4]; w * h],
        depth: vec![f32::NEG_INFINITY; w * h],
    };
    // A scene that moves is fitted by the box around it at all times.
    let bounds = match &scene.animation {
        Some(a) => Some(a.bounds),
        None => scene.bounds(),
    };
    // What takes each mesh that moves to where it is, with its inverse
    // for the normals: none when it has none, as at a scale of 0.
    let poses: Vec<Option<(Matrix, Option<Matrix>)>> = match &scene.animation {
        Some(a) => a
            .poses(seconds)
            .into_iter()
            .map(|m| m.map(|m| (m, invert(&m))))
            .collect(),
        None => Vec::new(),
    };
    // The corners of the meshes that move each on their own, by their
    // shapes and skins, where they are then.
    let deformed = scene
        .animation
        .as_ref()
        .map(|a| a.deformed(seconds))
        .unwrap_or_default();
    if let Some((lo, hi)) = bounds {
        let center = zip_with(lo, hi, |l, h| (l + h) / 2.0);
        let radius = zip_with(hi, lo, |h, l| (h - l) / 2.0)
            .iter()
            .map(|d| d * d)
            .sum::<f32>()
            .sqrt();
        let radius = if radius > 0.0 && radius.is_finite() {
            radius
        } else {
            1.0
        };
        let camera = Camera {
            turn: turn(view),
            center,
            scale: w.min(h) as f32 / 2.0 * 0.96 / radius,
            mid: [w as f32 / 2.0, h as f32 / 2.0],
            pixel: samples as f32,
        };
        // The opaque meshes first, then those that let the others show
        // through, over them.
        for translucent in [false, true] {
            for (i, mesh) in scene.meshes.iter().enumerate() {
                let lets = mesh.material.translucent || mesh.material.color[3] < 0.999;
                if lets == translucent {
                    let pose = poses.get(i).and_then(Option::as_ref);
                    // A mesh that moves each corner on its own, at the
                    // time.
                    let (positions, normals) = match deformed.get(i).and_then(Option::as_ref) {
                        Some((p, n)) if p.len() == mesh.positions.len() => (p, n),
                        _ => (&mesh.positions, &mesh.normals),
                    };
                    draw(
                        &mut target,
                        &camera,
                        mesh,
                        (positions, normals),
                        pose,
                        &scene.textures,
                        translucent,
                    );
                    strokes(&mut target, &camera, mesh, positions, pose, translucent);
                }
            }
        }
    }
    Some(resolve(&target, width as usize, height as usize, samples))
}

/// The pixels drawn into, at the samples' resolution.
struct Target {
    width: usize,
    height: usize,
    /// Premultiplied colors from 0 to 1.
    color: Vec<[f32; 4]>,
    /// The depth of what is nearest, larger nearer.
    depth: Vec<f32>,
}

/// Where the model is seen from.
struct Camera {
    turn: [[f32; 3]; 3],
    center: [f32; 3],
    scale: f32,
    mid: [f32; 2],
    /// The samples a side of a pixel.
    pixel: f32,
}

impl Camera {
    /// A point in the picture: its x and y in samples, and its depth.
    fn project(&self, p: [f32; 3]) -> [f32; 3] {
        let v = apply(&self.turn, zip_with(p, self.center, |a, b| a - b));
        [
            self.mid[0] + v[0] * self.scale,
            self.mid[1] - v[1] * self.scale,
            v[2],
        ]
    }
}

/// The matrix of the turn of a view: yaw, then pitch, then roll.
fn turn(view: View) -> [[f32; 3]; 3] {
    let (sy, cy) = view.yaw.to_radians().sin_cos();
    let (sp, cp) = view.pitch.to_radians().sin_cos();
    let (sr, cr) = view.roll.to_radians().sin_cos();
    // Yaw about Y takes +X toward the viewer; pitch about X takes +Y
    // toward the viewer; roll about Z takes +Y to -X, to the left.
    let yaw = [[cy, 0.0, -sy], [0.0, 1.0, 0.0], [sy, 0.0, cy]];
    let pitch = [[1.0, 0.0, 0.0], [0.0, cp, -sp], [0.0, sp, cp]];
    let roll = [[cr, -sr, 0.0], [sr, cr, 0.0], [0.0, 0.0, 1.0]];
    product(&roll, &product(&pitch, &yaw))
}

/// The product `a` times `b` of two turns: `b`, then `a`.
fn product(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    a.map(|row| {
        let mut out = [0.0; 3];
        for (x, b_row) in row.iter().zip(b) {
            for (o, y) in out.iter_mut().zip(b_row) {
                *o += x * y;
            }
        }
        out
    })
}

fn apply(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// The texel of a texture at a coordinate, repeated past its edges, with
/// V up.
fn sample(texture: &Texture, uv: [f32; 2]) -> [f32; 4] {
    let (w, h) = (texture.width as usize, texture.height as usize);
    if w == 0 || h == 0 {
        return [1.0; 4];
    }
    let u = uv[0] - uv[0].floor();
    let v = 1.0 - (uv[1] - uv[1].floor());
    let x = ((u * w as f32) as usize).min(w - 1);
    let y = ((v * h as f32) as usize).min(h - 1);
    let at = (y * w + x) * 4;
    match texture.rgba.get(at..at + 4) {
        Some(&[r, g, b, a]) => [r, g, b, a].map(|v| f32::from(v) / 255.0),
        _ => [1.0; 4],
    }
}

/// Draws the triangles of a mesh.
fn draw(
    target: &mut Target,
    camera: &Camera,
    mesh: &Mesh,
    (positions, normals): (&[[f32; 3]], &[[f32; 3]]),
    pose: Option<&(Matrix, Option<Matrix>)>,
    textures: &[Texture],
    translucent: bool,
) {
    let texture = mesh.material.texture.and_then(|t| textures.get(t));
    let light = {
        let n = (LIGHT[0] * LIGHT[0] + LIGHT[1] * LIGHT[1] + LIGHT[2] * LIGHT[2]).sqrt();
        LIGHT.map(|c| c / n)
    };
    let place = |p: [f32; 3]| pose.map_or(p, |(m, _)| point(m, p));
    for tri in &mesh.triangles {
        let idx = tri.map(|i| i as usize);
        let [Some(a), Some(b), Some(c)] =
            idx.map(|i| positions.get(i).map(|p| camera.project(place(*p))))
        else {
            continue;
        };
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        let normals = idx.map(|i| {
            let n = normals.get(i)?;
            let n = match pose {
                None => *n,
                Some((_, Some(inverse))) => normal(inverse, *n),
                // Flat, as the normals have nowhere to go.
                Some((_, None)) => return None,
            };
            Some(apply(&camera.turn, n))
        });
        let uvs = idx.map(|i| mesh.uvs.get(i).copied());
        let colors = idx.map(|i| mesh.colors.get(i).copied());
        let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let x1 = (a[0].max(b[0]).max(c[0]).ceil().max(0.0) as usize).min(target.width);
        let y1 = (a[1].max(b[1]).max(c[1]).ceil().max(0.0) as usize).min(target.height);
        // A flat normal for corners that have none, from the corners
        // turned as the normals are, before they are put on the screen.
        let flat = {
            let [Some(ta), Some(tb), Some(tc)] =
                idx.map(|i| positions.get(i).map(|p| apply(&camera.turn, place(*p))))
            else {
                continue;
            };
            let e1 = [tb[0] - ta[0], tb[1] - ta[1], tb[2] - ta[2]];
            let e2 = [tc[0] - ta[0], tc[1] - ta[1], tc[2] - ta[2]];
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2])
                .sqrt()
                .max(f32::MIN_POSITIVE);
            n.map(|v| v / l)
        };
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let at = y * target.width + x;
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                if target.depth.get(at).is_none_or(|d| z <= *d) {
                    continue;
                }
                let weights = [w0, w1, w2];
                let mix3 = |v: [Option<[f32; 3]>; 3]| -> Option<[f32; 3]> {
                    let mut out = [0.0; 3];
                    for (w, v) in weights.iter().zip(v) {
                        out = zip_with(out, v?, |o, v| o + w * v);
                    }
                    Some(out)
                };
                let mut color = mesh.material.color;
                if let Some(c) = mix3(colors) {
                    color[..3].copy_from_slice(&c);
                }
                if let Some(t) = texture {
                    let uv = uvs
                        .iter()
                        .zip(&weights)
                        .try_fold([0.0f32; 2], |acc, (uv, w)| {
                            uv.map(|uv| [acc[0] + w * uv[0], acc[1] + w * uv[1]])
                        });
                    if let Some(uv) = uv {
                        let texel = sample(t, uv);
                        color = zip_with(color, texel, |c, t| c * t);
                    }
                }
                // A texture's clear texels cut the opaque meshes out.
                if !translucent && color[3] < mesh.material.cutoff {
                    continue;
                }
                let n = mix3(normals).unwrap_or(flat);
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                let lit = if l > 0.0 {
                    ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / l).abs()
                } else {
                    1.0
                };
                let shade = 0.3 + 0.7 * lit;
                let alpha = if translucent { color[3] } else { 1.0 };
                let [r, g, b, _] = color;
                let rgb = [r, g, b].map(|c| (c * shade).clamp(0.0, 1.0) * alpha);
                if let (Some(pixel), Some(depth)) =
                    (target.color.get_mut(at), target.depth.get_mut(at))
                {
                    if translucent {
                        for (p, c) in pixel.iter_mut().zip(rgb) {
                            *p = c + *p * (1.0 - alpha);
                        }
                        pixel[3] = alpha + pixel[3] * (1.0 - alpha);
                    } else {
                        *pixel = [rgb[0], rgb[1], rgb[2], 1.0];
                        *depth = z;
                    }
                }
            }
        }
    }
}

/// How wide a line is, and how wide a point, in pixels of the picture.
const LINE_WIDTH: f32 = 1.5;
const POINT_SIZE: f32 = 3.0;

/// Draws the lines and the points of a mesh, with no light, a little
/// nearer than they are, so that a line drawn on a face shows over it
/// (B-094).
fn strokes(
    target: &mut Target,
    camera: &Camera,
    mesh: &Mesh,
    positions: &[[f32; 3]],
    pose: Option<&(Matrix, Option<Matrix>)>,
    translucent: bool,
) {
    if mesh.lines.is_empty() && mesh.points.is_empty() {
        return;
    }
    let place = |p: [f32; 3]| pose.map_or(p, |(m, _)| point(m, p));
    let corner = |i: u32| -> Option<([f32; 3], [f32; 4])> {
        let p = camera.project(place(*positions.get(i as usize)?));
        if !p.iter().all(|v| v.is_finite()) {
            return None;
        }
        let mut color = mesh.material.color;
        if let Some(c) = mesh.colors.get(i as usize) {
            color[..3].copy_from_slice(c);
        }
        Some((p, color))
    };
    // A sample's worth of depth.
    let bias = 1.0 / camera.scale.max(f32::MIN_POSITIVE);
    let mut plot = |x: i64, y: i64, z: f32, color: [f32; 4]| {
        if x < 0 || y < 0 || x as usize >= target.width || y as usize >= target.height {
            return;
        }
        let at = y as usize * target.width + x as usize;
        let z = z + bias;
        if target.depth.get(at).is_none_or(|d| z <= *d) {
            return;
        }
        let alpha = if translucent { color[3] } else { 1.0 };
        let rgb = [color[0], color[1], color[2]].map(|c| c.clamp(0.0, 1.0) * alpha);
        if let (Some(pixel), Some(depth)) = (target.color.get_mut(at), target.depth.get_mut(at)) {
            if translucent {
                for (p, c) in pixel.iter_mut().zip(rgb) {
                    *p = c + *p * (1.0 - alpha);
                }
                pixel[3] = alpha + pixel[3] * (1.0 - alpha);
            } else {
                *pixel = [rgb[0], rgb[1], rgb[2], 1.0];
                *depth = z;
            }
        }
    };
    let half = LINE_WIDTH * camera.pixel / 2.0;
    for line in &mesh.lines {
        let (Some((a, ca)), Some((b, cb))) = (corner(line[0]), corner(line[1])) else {
            continue;
        };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        // Along the longer side of the picture, a span across the other
        // at each step, each sample once.
        let across_x = dy.abs() > dx.abs();
        let (from, to, d_along, d_across) = if across_x {
            (a[1], b[1], dy, dx)
        } else {
            (a[0], b[0], dx, dy)
        };
        let length = (dx * dx + dy * dy).sqrt();
        let span = if d_along == 0.0 {
            half
        } else {
            half * length / d_along.abs()
        };
        if !span.is_finite() {
            continue;
        }
        let start = from.min(to).floor() as i64;
        let end = from.max(to).ceil() as i64;
        // Against a line of a broken file that leaves the picture far.
        let limit = (target.width.max(target.height) as i64) * 2;
        let start = start.max(-limit);
        let end = end.min(limit);
        for along in start..=end {
            let centre = along as f32 + 0.5;
            let t = if d_along == 0.0 {
                0.0
            } else {
                ((centre - if across_x { a[1] } else { a[0] }) / d_along).clamp(0.0, 1.0)
            };
            let mid = if across_x { a[0] } else { a[1] } + t * d_across;
            let z = a[2] + t * (b[2] - a[2]);
            let color = zip_with(ca, cb, |p, q| p + t * (q - p));
            let lo = ((mid - span).floor() as i64).max(-limit);
            let hi = ((mid + span).ceil() as i64).min(limit);
            for across in lo..hi {
                let c = across as f32 + 0.5;
                if (c - mid).abs() > span {
                    continue;
                }
                if across_x {
                    plot(across, along, z, color);
                } else {
                    plot(along, across, z, color);
                }
            }
        }
    }
    let side = (POINT_SIZE * camera.pixel).round().max(1.0) as i64;
    for &p in &mesh.points {
        let Some((at, color)) = corner(p) else {
            continue;
        };
        // A point of a broken file far from the picture is left out,
        // before its corner can overflow.
        let limit = (target.width.max(target.height) as i64 + side) as f32;
        if at[0].abs() > limit || at[1].abs() > limit {
            continue;
        }
        let x0 = (at[0] - side as f32 / 2.0).round() as i64;
        let y0 = (at[1] - side as f32 / 2.0).round() as i64;
        for y in y0..y0 + side {
            for x in x0..x0 + side {
                plot(x, y, at[2], color);
            }
        }
    }
}

/// The picture at its size: the samples of each pixel averaged.
fn resolve(target: &Target, width: usize, height: usize, samples: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * height * 4);
    let n = (samples * samples) as f32;
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0f32; 4];
            for sy in 0..samples {
                for sx in 0..samples {
                    let at = (y * samples + sy) * target.width + x * samples + sx;
                    if let Some(p) = target.color.get(at) {
                        sum = zip_with(sum, *p, |s, v| s + v);
                    }
                }
            }
            out.extend(sum.map(|v| (v / n * 255.0).round().clamp(0.0, 255.0) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Material;

    fn square(color: [f32; 4], z: f32) -> Mesh {
        Mesh {
            positions: vec![
                [-1.0, -1.0, z],
                [1.0, -1.0, z],
                [1.0, 1.0, z],
                [-1.0, 1.0, z],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            material: Material {
                color,
                ..Material::default()
            },
            ..Mesh::default()
        }
    }

    fn pixel(image: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let at = (y * width + x) * 4;
        [image[at], image[at + 1], image[at + 2], image[at + 3]]
    }

    #[test]
    fn w116_a_roll_turns_the_top_to_the_left_after_the_yaw_and_pitch() {
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        let roll = View {
            roll: 90.0,
            ..View::default()
        };
        assert!(near(apply(&turn(roll), [0.0, 1.0, 0.0]), [-1.0, 0.0, 0.0]));
        // The roll comes last: the yaw has already brought +X to the
        // viewer, so the roll leaves it there.
        let both = View {
            yaw: 90.0,
            roll: 90.0,
            ..View::default()
        };
        let toward = apply(&turn(both), [1.0, 0.0, 0.0]);
        assert!(near(
            toward,
            apply(
                &turn(View {
                    yaw: 90.0,
                    ..View::default()
                }),
                [1.0, 0.0, 0.0]
            )
        ));
    }

    #[test]
    fn w116_the_nearest_triangle_shows_and_the_rest_is_clear() {
        let scene = Scene {
            meshes: vec![
                square([1.0, 0.0, 0.0, 1.0], 0.0),
                square([0.0, 0.0, 1.0, 1.0], 0.5),
            ],
            textures: Vec::new(),
            ..Default::default()
        };
        let image = render(&scene, View::default(), 40, 40).unwrap();
        assert_eq!(image.len(), 40 * 40 * 4);
        let center = pixel(&image, 40, 20, 20);
        assert_eq!(center[3], 255);
        assert!(center[2] > 100 && center[0] == 0, "{center:?}");
        // The square fits its sphere, so the corners are clear.
        assert_eq!(pixel(&image, 40, 0, 0), [0; 4]);
        // Turned half round, the red one is in front.
        let back = render(
            &scene,
            View {
                yaw: 180.0,
                ..View::default()
            },
            40,
            40,
        )
        .unwrap();
        let center = pixel(&back, 40, 20, 20);
        assert!(center[0] > 100 && center[2] == 0, "{center:?}");
        assert!(render(&scene, View::default(), 0, 10).is_none());
        assert!(render(&scene, View::default(), MAX_SIDE + 1, 10).is_none());
    }

    #[test]
    fn w116_textures_and_translucent_meshes() {
        let mut quad = square([1.0; 4], 0.0);
        quad.uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        quad.material.texture = Some(0);
        let texture = Texture {
            width: 2,
            height: 2,
            // Red and green on the top row, blue and white below.
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        };
        let scene = Scene {
            meshes: vec![quad],
            textures: vec![texture],
            ..Default::default()
        };
        let image = render(&scene, View::default(), 100, 100).unwrap();
        let top_left = pixel(&image, 100, 30, 30);
        let bottom_left = pixel(&image, 100, 30, 70);
        assert!(top_left[0] > 100 && top_left[1] == 0, "{top_left:?}");
        assert!(
            bottom_left[2] > 100 && bottom_left[0] == 0,
            "{bottom_left:?}"
        );

        let scene = Scene {
            meshes: vec![square([1.0, 1.0, 1.0, 0.5], 0.0)],
            textures: Vec::new(),
            ..Default::default()
        };
        let image = render(&scene, View::default(), 20, 20).unwrap();
        let center = pixel(&image, 20, 10, 10);
        assert!((120..=135).contains(&center[3]), "{center:?}");
        assert!(center[0] <= center[3]);
    }

    #[test]
    fn b_094_lines_and_points_are_drawn_thin_and_over_the_faces_they_lie_on() {
        // A red square, a green line across it on its face, and a blue
        // point at its corner.
        let mut lines = square([1.0, 0.0, 0.0, 1.0], 0.0);
        lines.triangles.clear();
        lines.lines = vec![[0, 2]];
        lines.material.color = [0.0, 1.0, 0.0, 1.0];
        let mut points = square([0.0, 0.0, 1.0, 1.0], 0.0);
        points.triangles.clear();
        points.points = vec![1];
        let scene = Scene {
            meshes: vec![square([1.0, 0.0, 0.0, 1.0], 0.0), lines, points],
            ..Default::default()
        };
        let image = render(&scene, View::default(), 100, 100).unwrap();
        // The diagonal from the lower left to the upper right is green,
        // the square beside it red.
        let on = (45..55)
            .map(|x| pixel(&image, 100, x, 50))
            .max_by_key(|p| p[1])
            .unwrap();
        assert!(on[1] > 200 && on[0] < 60, "{on:?}");
        let off = pixel(&image, 100, 40, 40);
        assert!(off[0] > 100 && off[1] == 0, "{off:?}");
        // A pixel or two wide.
        let wide = (40..60)
            .filter(|&x| pixel(&image, 100, x, 50)[1] > 100)
            .count();
        assert!((1..=3).contains(&wide), "{wide}");
        // The point at the lower right corner, a few pixels square.
        let corner = (0..100)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(&image, 100, x, y)[2] > 100)
            .count();
        assert!((4..=16).contains(&corner), "{corner}");
        // Lines alone are a scene to draw.
        let alone = Scene {
            meshes: vec![scene.meshes[1].clone()],
            ..Default::default()
        };
        assert!(!alone.is_empty() && alone.bounds().is_some());
        let image = render(&alone, View::default(), 50, 50).unwrap();
        assert!(image.chunks(4).any(|p| p[1] > 200));
    }

    #[test]
    fn b_094_a_point_far_from_the_picture_is_left_out() {
        // A point so far that the scene has no size to measure: drawn
        // without overflowing.
        let mesh = Mesh {
            positions: vec![[0.0; 3], [1e20, 0.0, 0.0], [-1e20, 1e20, 0.0]],
            points: vec![0, 1, 2],
            lines: vec![[1, 2]],
            ..Mesh::default()
        };
        let scene = Scene {
            meshes: vec![mesh],
            ..Default::default()
        };
        render(&scene, View::default(), 20, 20).unwrap();
    }
}

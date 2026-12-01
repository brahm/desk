// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! A scene written as a GLB, which is how a document keeps a model read
//! from a format that it does not keep, as OBJ (D-033).
//!
//! Each mesh is a node of its own, with its normals, texture coordinates
//! and colors, and a material of its color and texture. A mesh that
//! does not move has its corners in the space of the scene; one that
//! moves hangs from the nodes of its joint and those above it, each
//! sampled through the animation as a translation, a rotation and a
//! scale, which loses only a shear of a node in its parent. A mesh whose
//! corners move each on its own keeps its shapes as morph targets, their
//! weights sampled through the animation, and its skin as a skin of the
//! nodes of its joints, its corners as they were bound. Read again, the
//! GLB draws as the scene does.

use serde_json::{Map, Value as Json, json};

use crate::matrix::{Matrix, at, decompose, normal, point};
use crate::{Error, Result, Scene, limits, texture};

const FLOAT: u32 = 5126;
const UINT: u32 = 5125;
const USHORT: u32 = 5123;

/// The buffer, views and accessors of the GLB being written.
#[derive(Default)]
struct Writer {
    bin: Vec<u8>,
    views: Vec<Json>,
    accessors: Vec<Json>,
}

impl Writer {
    fn view(&mut self, data: &[u8]) -> Result<usize> {
        let at = self.bin.len().next_multiple_of(4);
        if (at + data.len()) as u64 > limits::FILE_BYTES {
            return Err(Error::TooLarge);
        }
        self.bin.resize(at, 0);
        self.bin.extend_from_slice(data);
        self.views
            .push(json!({"buffer": 0, "byteOffset": at, "byteLength": data.len()}));
        Ok(self.views.len() - 1)
    }

    fn floats<const N: usize>(&mut self, values: &[[f32; N]], bounds: bool) -> Result<usize> {
        let data: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let view = self.view(&data)?;
        let kind = match N {
            1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            16 => "MAT4",
            _ => "VEC4",
        };
        let mut accessor = Map::new();
        accessor.insert("bufferView".into(), view.into());
        accessor.insert("componentType".into(), FLOAT.into());
        accessor.insert("count".into(), values.len().into());
        accessor.insert("type".into(), kind.into());
        if bounds {
            let mut lo = [f32::INFINITY; N];
            let mut hi = [f32::NEG_INFINITY; N];
            for v in values {
                lo = crate::zip_with(lo, *v, f32::min);
                hi = crate::zip_with(hi, *v, f32::max);
            }
            accessor.insert("min".into(), json!(lo.as_slice()));
            accessor.insert("max".into(), json!(hi.as_slice()));
        }
        let accessor = Json::Object(accessor);
        self.accessors.push(accessor);
        Ok(self.accessors.len() - 1)
    }

    /// The joints of the skin of each corner.
    fn joints(&mut self, values: &[[u16; 4]]) -> Result<usize> {
        let data: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let view = self.view(&data)?;
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": USHORT,
            "count": values.len(),
            "type": "VEC4",
        }));
        Ok(self.accessors.len() - 1)
    }

    fn indices(&mut self, indices: &[u32]) -> Result<usize> {
        let data: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&data)?;
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": UINT,
            "count": indices.len(),
            "type": "SCALAR",
        }));
        Ok(self.accessors.len() - 1)
    }
}

/// How many times a second the animation of a scene is sampled, and the
/// most samples.
const RATE: f32 = 30.0;
const MOST_SAMPLES: usize = 3600;

/// A place as a translation, a rotation and a scale; one with no scale
/// on an axis keeps its translation, and nothing else.
fn trs(m: Option<&Matrix>) -> ([f64; 3], [f64; 4], [f64; 3]) {
    match m {
        Some(m) => decompose(m).unwrap_or((
            [0, 1, 2].map(|c| at(m, 3, c)),
            [0.0, 0.0, 0.0, 1.0],
            [0.0; 3],
        )),
        None => ([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]),
    }
}

/// Puts a node under another.
fn adopt(nodes: &mut [Map<String, Json>], parent: usize, child: usize) {
    let Some(p) = nodes.get_mut(parent) else {
        return;
    };
    match p.get_mut("children") {
        Some(Json::Array(children)) => children.push(child.into()),
        _ => {
            p.insert("children".into(), json!([child]));
        }
    }
}

/// Writes the meshes of a scene, and how they move, as a GLB. `pictures` are
/// the files of its textures, by their indices, where they are kept as
/// they were; the others are written as PNG.
pub(crate) fn write(scene: &Scene, pictures: &[Option<Vec<u8>>]) -> Result<Vec<u8>> {
    let mut w = Writer::default();
    let mut images = Vec::new();
    for (i, t) in scene.textures.iter().enumerate() {
        let data = match pictures.get(i) {
            Some(Some(bytes)) => bytes.clone(),
            _ => texture::encode(t).ok_or_else(|| crate::malformed("a texture to write"))?,
        };
        let kind = if data.starts_with(&[0xFF, 0xD8]) {
            "image/jpeg"
        } else {
            "image/png"
        };
        let view = w.view(&data)?;
        images.push(json!({"bufferView": view, "mimeType": kind}));
    }
    let textures: Vec<Json> = (0..images.len()).map(|i| json!({"source": i})).collect();
    let mut nodes: Vec<Map<String, Json>> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut channels = Vec::new();
    let mut samplers = Vec::new();
    // The nodes of the joints that meshes hang from, and of those above
    // them, each moved by the samples of its place in its parent; a mesh
    // that moves hangs from the node of its joint, its corners in the
    // space of that node, so that a parent with a scale that differs by
    // axis bends what turns under it as it does in the scene.
    let mut joint_nodes: Vec<Option<usize>> = Vec::new();
    let mut rest_worlds = Vec::new();
    let mut times: Vec<[f32; 1]> = Vec::new();
    let mut time_accessor = None;
    if let Some(a) = &scene.animation {
        rest_worlds = a.worlds(None);
        let mut needed = vec![false; a.joints.len()];
        for i in 0..scene.meshes.len() {
            // The joint of the mesh, and those of its skin.
            let skin = a.deform(i).and_then(|d| d.skin.as_ref());
            let starts = a.binding(i).map(|(j, _)| j).into_iter().chain(
                skin.into_iter()
                    .flat_map(|s| s.joints.iter().map(|(j, _)| *j)),
            );
            for start in starts {
                let mut joint = Some(start);
                while let Some(j) = joint {
                    match needed.get_mut(j) {
                        Some(n) if !*n => *n = true,
                        _ => break,
                    }
                    joint = a.joints.get(j).and_then(|j| j.parent);
                }
            }
        }
        let steps = ((a.duration() * RATE).ceil() as usize).clamp(1, MOST_SAMPLES);
        times = (0..=steps)
            .map(|k| [a.duration() * k as f32 / steps as f32])
            .collect();
        let samples: Vec<Vec<Matrix>> = times.iter().map(|[t]| a.locals(Some(*t))).collect();
        let rest = a.locals(None);
        joint_nodes = vec![None; a.joints.len()];
        for (j, joint) in a.joints.iter().enumerate() {
            if !needed.get(j).copied().unwrap_or(false) {
                continue;
            }
            let mut node = Map::new();
            let (t, r, s) = trs(rest.get(j));
            node.insert("translation".into(), json!(t.as_slice()));
            node.insert("rotation".into(), json!(r.as_slice()));
            node.insert("scale".into(), json!(s.as_slice()));
            let index = nodes.len();
            nodes.push(node);
            match joint
                .parent
                .and_then(|p| joint_nodes.get(p).copied().flatten())
            {
                Some(p) => adopt(&mut nodes, p, index),
                None => roots.push(index),
            }
            if let Some(n) = joint_nodes.get_mut(j) {
                *n = Some(index);
            }
            let first = samples.first().and_then(|s| s.get(j));
            if samples.iter().all(|s| s.get(j) == first) {
                continue;
            }
            let input = match time_accessor {
                Some(a) => a,
                None => {
                    let a = w.floats(&times, true)?;
                    time_accessor = Some(a);
                    a
                }
            };
            let mut ts = Vec::new();
            let mut rs: Vec<[f32; 4]> = Vec::new();
            let mut ss = Vec::new();
            for sample in &samples {
                let (t, r, s) = trs(sample.get(j));
                let mut r = r.map(|v| v as f32);
                // The short way from the turn before.
                if let Some(last) = rs.last()
                    && last.iter().zip(&r).map(|(a, b)| a * b).sum::<f32>() < 0.0
                {
                    r = r.map(|v| -v);
                }
                ts.push(t.map(|v| v as f32));
                rs.push(r);
                ss.push(s.map(|v| v as f32));
            }
            for (path, output) in [
                ("translation", w.floats(&ts, false)?),
                ("rotation", w.floats(&rs, false)?),
                ("scale", w.floats(&ss, false)?),
            ] {
                samplers.push(json!({"input": input, "output": output}));
                channels.push(json!({
                    "sampler": samplers.len() - 1,
                    "target": {"node": index, "path": path},
                }));
            }
        }
    }
    let mut meshes = Vec::new();
    let mut materials = Vec::new();
    let mut skins = Vec::new();
    for (index, mesh) in scene.meshes.iter().enumerate() {
        let count = mesh.positions.len();
        if (mesh.triangles.is_empty() && mesh.lines.is_empty() && mesh.points.is_empty())
            || count == 0
        {
            continue;
        }
        // The node the mesh hangs from, and its corners in its space.
        let binding = scene.animation.as_ref().and_then(|a| a.binding(index));
        let parent = binding.and_then(|(j, _)| joint_nodes.get(j).copied().flatten());
        let into = binding
            .filter(|_| parent.is_some())
            .and_then(|(j, inverse)| Some((inverse?, rest_worlds.get(j)?)));
        // A mesh whose corners move each on its own is written as they
        // are before its shapes and skin.
        let deform = scene
            .animation
            .as_ref()
            .and_then(|a| a.deform(index))
            .filter(|d| d.positions.len() == count);
        let skin = deform.and_then(|d| d.skin.as_ref()).filter(|s| {
            s.influences.len() == count
                && s.joints
                    .iter()
                    .all(|(j, _)| joint_nodes.get(*j).copied().flatten().is_some())
        });
        let (kept_positions, kept_normals) = match deform {
            Some(d) => (&d.positions, &d.normals),
            None => (&mesh.positions, &mesh.normals),
        };
        let into = into.filter(|_| skin.is_none());
        let place = |p: &[[f32; 3]]| -> Vec<[f32; 3]> {
            match into {
                Some((inverse, _)) => p.iter().map(|p| point(inverse, *p)).collect(),
                None => p.to_vec(),
            }
        };
        let turn = |n: &[[f32; 3]]| -> Vec<[f32; 3]> {
            match into {
                Some((_, world)) => n.iter().map(|n| normal(world, *n)).collect(),
                None => n.to_vec(),
            }
        };
        // How far the corners of a shape go, in the space they are
        // written in.
        let shift = |d: &[[f32; 3]]| -> Vec<[f32; 3]> {
            match into {
                Some((inverse, _)) => {
                    let origin = point(inverse, [0.0; 3]);
                    d.iter()
                        .map(|d| crate::zip_with(point(inverse, *d), origin, |a, b| a - b))
                        .collect()
                }
                None => d.to_vec(),
            }
        };
        let positions = place(kept_positions);
        let normals = turn(kept_normals);
        let mut attributes = serde_json::Map::new();
        attributes.insert("POSITION".into(), w.floats(&positions, true)?.into());
        if normals.len() == count {
            attributes.insert("NORMAL".into(), w.floats(&normals, false)?.into());
        }
        if let Some(s) = skin {
            let joints: Vec<[u16; 4]> = s.influences.iter().map(|i| i.map(|(j, _)| j)).collect();
            let weights: Vec<[f32; 4]> = s.influences.iter().map(|i| i.map(|(_, w)| w)).collect();
            attributes.insert("JOINTS_0".into(), w.joints(&joints)?.into());
            attributes.insert("WEIGHTS_0".into(), w.floats(&weights, false)?.into());
        }
        let mut targets = Vec::new();
        for shape in deform.map(|d| d.shapes.as_slice()).unwrap_or_default() {
            let mut target = Map::new();
            let moved = shift(&shape.positions);
            if moved.len() != count {
                continue;
            }
            target.insert("POSITION".into(), w.floats(&moved, true)?.into());
            if shape.normals.len() == count && normals.len() == count {
                target.insert(
                    "NORMAL".into(),
                    w.floats(&turn(&shape.normals), false)?.into(),
                );
            }
            targets.push(Json::Object(target));
        }
        // A shape left out leaves them all out, as the weights go by
        // their place.
        if targets.len() != deform.map_or(0, |d| d.shapes.len()) {
            targets.clear();
        }
        let m = &mesh.material;
        let texture = m
            .texture
            .filter(|t| *t < images.len() && mesh.uvs.len() == count);
        if texture.is_some() {
            // V goes down in glTF.
            let uvs: Vec<[f32; 2]> = mesh.uvs.iter().map(|[u, v]| [*u, 1.0 - v]).collect();
            attributes.insert("TEXCOORD_0".into(), w.floats(&uvs, false)?.into());
        }
        // The colors of the corners stand for that of the material, which
        // glTF multiplies them by.
        let mut color = m.color;
        if mesh.colors.len() == count {
            attributes.insert("COLOR_0".into(), w.floats(&mesh.colors, false)?.into());
            color[..3].copy_from_slice(&[1.0; 3]);
        }
        // Triangles, lines and points, each a primitive of the mesh
        // (B-094).
        let mut kinds = Vec::new();
        for (mode, indices) in [
            (4, mesh.triangles.as_flattened()),
            (1, mesh.lines.as_flattened()),
            (0, mesh.points.as_slice()),
        ] {
            if !indices.is_empty() {
                kinds.push((mode, w.indices(indices)?));
            }
        }
        let opaque_texture = texture
            .and_then(|t| scene.textures.get(t))
            .is_none_or(|t| t.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        let mut material = Map::new();
        if m.translucent || m.color[3] < 0.999 {
            material.insert("alphaMode".into(), "BLEND".into());
        } else {
            color[3] = 1.0;
            if !opaque_texture {
                material.insert("alphaMode".into(), "MASK".into());
                material.insert("alphaCutoff".into(), m.cutoff.into());
            }
        }
        let mut pbr = Map::new();
        pbr.insert("baseColorFactor".into(), json!(color.as_slice()));
        pbr.insert("metallicFactor".into(), 0.0.into());
        pbr.insert("roughnessFactor".into(), 1.0.into());
        if let Some(t) = texture {
            pbr.insert("baseColorTexture".into(), json!({"index": t}));
        }
        material.insert("pbrMetallicRoughness".into(), Json::Object(pbr));
        let material = Json::Object(material);
        materials.push(material);
        let material = materials.len() - 1;
        let mut primitives: Vec<Json> = kinds
            .iter()
            .map(|&(mode, indices)| {
                let mut p = json!({
                    "attributes": attributes,
                    "indices": indices,
                    "material": material,
                });
                if mode != 4
                    && let Some(p) = p.as_object_mut()
                {
                    p.insert("mode".into(), mode.into());
                }
                p
            })
            .collect();
        let mut gltf_mesh = Map::new();
        let at = nodes.len();
        if let (Some(d), false) = (deform, targets.is_empty()) {
            for p in primitives.iter_mut().filter_map(Json::as_object_mut) {
                p.insert("targets".into(), targets.clone().into());
            }
            gltf_mesh.insert("weights".into(), json!(d.weights_at(None)));
            if d.track.is_some() && !times.is_empty() {
                let input = match time_accessor {
                    Some(a) => a,
                    None => {
                        let a = w.floats(&times, true)?;
                        time_accessor = Some(a);
                        a
                    }
                };
                let values: Vec<[f32; 1]> = times
                    .iter()
                    .flat_map(|[t]| d.weights_at(Some(*t)))
                    .map(|v| [v])
                    .collect();
                samplers.push(json!({"input": input, "output": w.floats(&values, false)?}));
                channels.push(json!({
                    "sampler": samplers.len() - 1,
                    "target": {"node": at, "path": "weights"},
                }));
            }
        }
        gltf_mesh.insert("primitives".into(), Json::Array(primitives));
        meshes.push(Json::Object(gltf_mesh));
        let mut node = Map::new();
        node.insert("mesh".into(), (meshes.len() - 1).into());
        if let Some(s) = skin {
            let mut binds: Vec<[f32; 16]> = Vec::new();
            for (_, m) in &s.joints {
                binds.push(m.map(|v| v as f32));
            }
            let joints: Vec<usize> = s
                .joints
                .iter()
                .filter_map(|(j, _)| joint_nodes.get(*j).copied().flatten())
                .collect();
            skins.push(json!({
                "joints": joints,
                "inverseBindMatrices": w.floats(&binds, false)?,
            }));
            node.insert("skin".into(), (skins.len() - 1).into());
        }
        nodes.push(node);
        // A mesh with a skin is placed by its joints alone.
        match parent.filter(|_| skin.is_none()) {
            Some(p) => adopt(&mut nodes, p, at),
            None => roots.push(at),
        }
    }
    if meshes.is_empty() {
        return Err(Error::Empty);
    }
    w.bin.resize(w.bin.len().next_multiple_of(4), 0);
    let mut document = json!({
        "asset": {"version": "2.0", "generator": "Desk"},
        "scene": 0,
        "scenes": [{"nodes": roots}],
        "nodes": nodes.into_iter().map(Json::Object).collect::<Vec<_>>(),
        "meshes": meshes,
        "materials": materials,
        "buffers": [{"byteLength": w.bin.len()}],
        "bufferViews": w.views,
        "accessors": w.accessors,
    });
    if !channels.is_empty()
        && let Some(d) = document.as_object_mut()
    {
        d.insert(
            "animations".into(),
            json!([{"channels": channels, "samplers": samplers}]),
        );
    }
    if !skins.is_empty()
        && let Some(d) = document.as_object_mut()
    {
        d.insert("skins".into(), skins.into());
    }
    if !images.is_empty()
        && let Some(d) = document.as_object_mut()
    {
        d.insert("images".into(), images.into());
        d.insert("textures".into(), textures.into());
    }
    crate::gltf::glb(&document, &w.bin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{View, render};

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    #[test]
    fn b_082_a_skin_and_a_shape_move_the_corners_and_are_written_again() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/skinned.glb");
        let scene = crate::gltf::read(&std::fs::read(path).unwrap()).unwrap();
        let check = |scene: &Scene| {
            let mesh = &scene.meshes[0];
            // At rest, as the file has the corners.
            assert!(close(mesh.positions[0], [-0.5, 0.0, 0.0]));
            assert!(close(mesh.positions[5], [0.5, 2.0, 0.0]));
            let a = scene.animation.as_ref().unwrap();
            assert_eq!(a.duration(), 1.0);
            let (p, n) = a.deformed(Some(1.0))[0].clone().unwrap();
            // The top turned a quarter about the joint at 1 up, the bottom
            // moved by the shape.
            assert!(close(p[4], [-1.0, 0.5, 0.0]), "{:?}", p[4]);
            assert!(close(p[5], [-1.0, 1.5, 0.0]), "{:?}", p[5]);
            assert!(close(p[0], [-0.5, 0.0, 1.0]), "{:?}", p[0]);
            assert_eq!(n.len(), 6);
            let (lo, hi) = a.bounds;
            assert!(
                lo[0] <= -1.0 && hi[1] >= 2.0 && hi[2] >= 1.0,
                "{lo:?} {hi:?}"
            );
        };
        check(&scene);
        let again = crate::gltf::read(&write(&scene, &[]).unwrap()).unwrap();
        check(&again);
        // Drawn as it moves.
        let view = View::default();
        assert_ne!(
            crate::render_at(&again, view, 0.0, 48, 48),
            crate::render_at(&again, view, 1.0, 48, 48)
        );
    }

    #[test]
    fn w116_a_scene_written_as_a_glb_draws_as_it_did() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/obj");
        for name in ["box.obj", "colors.obj"] {
            let bytes = std::fs::read(format!("{folder}/{name}")).unwrap();
            let read =
                crate::obj::read(&bytes, &mut |p| std::fs::read(format!("{folder}/{p}")).ok())
                    .unwrap();
            let again = crate::gltf::read(&write(&read.scene, &read.pictures).unwrap()).unwrap();
            assert_eq!(again.textures, read.scene.textures, "{name}");
            for view in [
                View::default(),
                View {
                    yaw: 30.0,
                    pitch: 60.0,
                    roll: 0.0,
                },
            ] {
                assert_eq!(
                    render(&again, view, 48, 48),
                    render(&read.scene, view, 48, 48),
                    "{name}"
                );
            }
        }
        // A scene that moves moves as it did, at the times it is sampled.
        let scene = crate::gltf::read(include_bytes!("../tests/data/animated.glb")).unwrap();
        let again = crate::gltf::read(&write(&scene, &[]).unwrap()).unwrap();
        let animation = again.animation.as_ref().unwrap();
        assert!((animation.duration() - 2.0).abs() < 1e-6);
        for time in [0.0, 0.5, 1.0, 1.5, 2.0] {
            let view = View::default();
            let a = crate::render_at(&scene, view, time, 48, 48).unwrap();
            let b = crate::render_at(&again, view, time, 48, 48).unwrap();
            let apart = a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 8))
                .count();
            assert!(apart < 48 * 48 / 100, "{time}: {apart}");
        }
        // What turns under a parent of a scale that differs by axis is
        // bent by it, in the GLB as in the scene.
        let usda = br#"#usda 1.0
(
    timeCodesPerSecond = 1
    startTimeCode = 0
)
def Xform "Tall"
{
    float3 xformOp:scale = (1, 3, 1)
    uniform token[] xformOpOrder = ["xformOp:scale"]
    def Xform "Turn"
    {
        float xformOp:rotateZ.timeSamples = { 0: 0, 1: 45, 2: 90 }
        uniform token[] xformOpOrder = ["xformOp:rotateZ"]
        def Mesh "Bar"
        {
            point3f[] points = [(-1, -0.1, 0), (1, -0.1, 0), (1, 0.1, 0), (-1, 0.1, 0)]
            int[] faceVertexCounts = [4]
            int[] faceVertexIndices = [0, 1, 2, 3]
        }
    }
}
"#;
        let scene = crate::read_layer(usda).unwrap();
        let again = crate::gltf::read(&write(&scene, &[]).unwrap()).unwrap();
        for time in [0.0, 0.5, 1.0, 1.5, 2.0] {
            let view = View::default();
            let a = crate::render_at(&scene, view, time, 48, 48).unwrap();
            let b = crate::render_at(&again, view, time, 48, 48).unwrap();
            let apart = a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 8))
                .count();
            assert!(apart < 48 * 48 / 100, "bent at {time}: {apart}");
        }
        // A texture with no file is written as a PNG, and one that cuts
        // out keeps its alpha.
        let mut scene = crate::Scene {
            meshes: vec![crate::Mesh {
                positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                uvs: vec![[0.0; 2], [1.0, 0.0], [0.0, 1.0]],
                triangles: vec![[0, 1, 2]],
                material: crate::Material {
                    texture: Some(0),
                    cutoff: 0.25,
                    ..crate::Material::default()
                },
                ..crate::Mesh::default()
            }],
            textures: vec![crate::Texture {
                width: 1,
                height: 2,
                rgba: vec![10, 20, 30, 0, 40, 50, 60, 255],
            }],
            animation: None,
        };
        let again = crate::gltf::read(&write(&scene, &[]).unwrap()).unwrap();
        assert_eq!(again, scene);
        scene.meshes.clear();
        assert_eq!(write(&scene, &[]), Err(Error::Empty));
    }

    #[test]
    fn b_094_lines_and_points_are_kept_as_primitives_of_their_own() {
        let mesh = crate::Mesh {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            colors: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            triangles: vec![[0, 1, 2]],
            lines: vec![[0, 1], [1, 2]],
            points: vec![2],
            ..crate::Mesh::default()
        };
        let scene = crate::Scene {
            meshes: vec![mesh.clone()],
            ..crate::Scene::default()
        };
        let again = crate::gltf::read(&write(&scene, &[]).unwrap()).unwrap();
        // One mesh of each kind, with the same corners.
        assert_eq!(again.meshes.len(), 3);
        let kinds: Vec<_> = again
            .meshes
            .iter()
            .map(|m| (m.triangles.len(), m.lines.clone(), m.points.clone()))
            .collect();
        assert_eq!(
            kinds,
            [
                (1, vec![], vec![]),
                (0, mesh.lines.clone(), vec![]),
                (0, vec![], vec![2]),
            ]
        );
        for m in &again.meshes {
            assert_eq!((&m.positions, &m.colors), (&mesh.positions, &mesh.colors));
        }
        // A model of lines alone is one to keep.
        let lines = crate::Scene {
            meshes: vec![crate::Mesh {
                triangles: Vec::new(),
                points: Vec::new(),
                ..mesh
            }],
            ..crate::Scene::default()
        };
        let again = crate::gltf::read(&write(&lines, &[]).unwrap()).unwrap();
        assert_eq!(again.meshes[0].lines, lines.meshes[0].lines);
    }
}

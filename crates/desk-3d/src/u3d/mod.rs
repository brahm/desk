// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! U3D, the Universal 3D format of ECMA-363 that PDF documents hold
//! (D-033). A file is a sequence of blocks: declarations, then the
//! continuations that give the meshes and the pictures they declared.
//! The blocks of a node or a resource come in chains with the modifiers
//! that change them, of which the shading one says which shaders color
//! the faces of a model.
//!
//! The reader takes the nodes of models with their places in the tree of
//! groups, their meshes (see [`clod`]) with the normals their base meshes
//! give, their sets of lines and points (see [`sets`]), and the colors
//! and textures of the materials their shaders name, of the first texture
//! layer, its coordinates moved by the matrix of the layer; a texture is
//! a JPEG, a PNG or a TIFF picture in the file or beside it. A node whose
//! animation modifier plays a single track moves by its motion (see
//! [`motion`]), and the files a U3D names beside it bring their nodes and
//! resources (B-094). Lights, views, the motions of bones and the texture
//! layers after the first are left. U3D is Z up; the scene is turned to
//! be Y up.

mod bits;
mod clod;
mod motion;
mod sets;

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use bits::Bits;
use clod::Clod;
use sets::{Kind, Set};

use crate::animation::{Animation, Interpolation, Joint, Local, MeshJoint, Path, Track};
use crate::matrix::{IDENTITY, Matrix, invert, mul, normal, point};
use crate::{Error, Material, Mesh, Result, Scene, Texture, limits, malformed, texture};

const HEADER: u32 = 0x0044_3355;
const FILE_REFERENCE: u32 = 0xFFFF_FF12;
const CHAIN: u32 = 0xFFFF_FF14;
const GROUP: u32 = 0xFFFF_FF21;
const MODEL: u32 = 0xFFFF_FF22;
const LIGHT: u32 = 0xFFFF_FF23;
const VIEW: u32 = 0xFFFF_FF24;
const CLOD_DECLARATION: u32 = 0xFFFF_FF31;
const CLOD_BASE: u32 = 0xFFFF_FF3B;
const CLOD_PROGRESSIVE: u32 = 0xFFFF_FF3C;
const POINT_SET: u32 = 0xFFFF_FF36;
const LINE_SET: u32 = 0xFFFF_FF37;
const POINT_SET_CONTINUATION: u32 = 0xFFFF_FF3E;
const LINE_SET_CONTINUATION: u32 = 0xFFFF_FF3F;
const ANIMATION: u32 = 0xFFFF_FF43;
const MOTION: u32 = 0xFFFF_FF56;
const SHADING: u32 = 0xFFFF_FF45;
const SHADER: u32 = 0xFFFF_FF53;
const MATERIAL: u32 = 0xFFFF_FF54;
const TEXTURE: u32 = 0xFFFF_FF55;
const TEXTURE_CONTINUATION: u32 = 0xFFFF_FF5C;

/// The profile of a file whose values are not compressed.
const NO_COMPRESSION: u32 = 0x4;
/// How many symbols the decoders of a file may read in all.
const SYMBOLS: u64 = 1 << 28;

/// Z up turned to Y up.
const STAGE: Matrix = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 0.0, -1.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Whether the bytes are those of a U3D file: its header block first.
pub(crate) fn is_u3d(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && bytes.starts_with(&HEADER.to_le_bytes())
}

/// A block: its type and its data.
struct Block<'a> {
    kind: u32,
    data: &'a [u8],
}

/// The blocks of some bytes, one after the other.
fn blocks(bytes: &[u8]) -> Result<Vec<Block<'_>>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let word = |at: usize| {
        bytes
            .get(at..at + 4)
            .and_then(|w| <[u8; 4]>::try_from(w).ok())
            .map(u32::from_le_bytes)
    };
    while at + 12 <= bytes.len() {
        let (Some(kind), Some(size), Some(meta)) = (word(at), word(at + 4), word(at + 8)) else {
            break;
        };
        let from = at + 12;
        let data = bytes
            .get(from..from + size as usize)
            .ok_or_else(|| malformed("a U3D block past the end of its file"))?;
        out.push(Block { kind, data });
        let pad = |n: u32| (n as usize).div_ceil(4) * 4;
        at = from + pad(size) + pad(meta);
    }
    Ok(out)
}

/// The shaders of each shading of a model, by the shading of its faces.
type Shaders = Vec<Vec<String>>;

/// A node of the tree: its parents with where it is in each, and for a
/// model the mesh it draws and the shaders that color it.
#[derive(Default)]
struct Node {
    parents: Vec<(String, Matrix)>,
    resource: Option<String>,
    visible: bool,
    shading: Option<Shaders>,
    /// The motion its animation modifier plays on it (B-094).
    play: Option<motion::Play>,
}

/// A shader: its material, and the texture of its first channel with
/// the layer of texture coordinates it takes.
struct Shader {
    material: String,
    texture: Option<Layer>,
}

/// The first texture layer of a shader.
struct Layer {
    /// The name of its texture.
    texture: String,
    /// The layer of texture coordinates it takes.
    coordinates: usize,
    /// How its coordinates are moved: the first two rows of the matrix
    /// of the layer, by column, taking `(u, v, s, t)` to
    /// `(m0 u + m2 v + m4 s + m6 t, m1 u + m3 v + m5 s + m7 t)`.
    transform: [f32; 8],
}

/// The transform of texture coordinates that leaves them as they are.
const SAME: [f32; 8] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];

/// Texture coordinates, of four components as U3D has them, moved by the
/// matrix of their layer.
fn moved(t: &[f32; 8], [u, v, s, w]: [f32; 4]) -> [f32; 2] {
    [
        t[0] * u + t[2] * v + t[4] * s + t[6] * w,
        t[1] * u + t[3] * v + t[5] * s + t[7] * w,
    ]
}

/// The pictures of a texture: how each is compressed, its channels, its
/// bytes, and the files beside the U3D it may be read from instead.
#[derive(Default)]
struct Pictures {
    images: Vec<(u8, u8, Vec<u8>, Vec<String>)>,
}

/// How deep files that name others go, and how many a file may bring
/// (B-094).
const REFERENCE_DEPTH: usize = 4;
const REFERENCES: usize = 16;

/// What a model resource draws: a mesh, or a set of lines or points
/// (B-094).
enum Geometry {
    Mesh(Clod),
    Set(Set),
}

/// All that a file declares.
#[derive(Default)]
struct File {
    plain: bool,
    symbols: u64,
    nodes: Vec<(String, Node)>,
    /// The meshes and the sets of lines and points, and the shading of
    /// the chain of each.
    clods: Vec<(Geometry, Option<Shaders>)>,
    /// The meshes by their names and those of their chains.
    by_name: HashMap<String, usize>,
    shaders: HashMap<String, Shader>,
    materials: HashMap<String, [f32; 4]>,
    textures: HashMap<String, Pictures>,
    /// The motions, by their names: their tracks with their keys.
    motions: HashMap<String, Vec<(String, Vec<motion::Key>)>>,
    /// The keys of the motions read, against [`limits::ANIMATION_KEYS`].
    keys: usize,
    /// Bytes of pictures read, against [`limits::FILE_BYTES`].
    picture_bytes: u64,
    /// The files that files name, read so far.
    references: usize,
}

impl File {
    fn bits<'a>(&mut self, data: &'a [u8]) -> Bits<'a> {
        Bits::new(data, self.plain, SYMBOLS.saturating_sub(self.symbols))
    }

    fn spent(&mut self, b: &Bits<'_>) {
        self.symbols = SYMBOLS - b.budget();
    }

    fn block(&mut self, block: &Block<'_>, chain: Option<&str>) -> Result<()> {
        match block.kind {
            CHAIN if chain.is_none() => self.chain(block.data),
            GROUP | MODEL | LIGHT | VIEW => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                let node = node(&mut b, block.kind)?;
                self.nodes.push((name, node));
                Ok(())
            }
            CLOD_DECLARATION => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                b.u32()?; // the index in its chain
                let declaration = clod::declaration(&mut b)?;
                self.declare(name, chain, Geometry::Mesh(Clod::new(declaration)));
                Ok(())
            }
            POINT_SET | LINE_SET => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                b.u32()?; // the index in its chain
                let kind = if block.kind == LINE_SET {
                    Kind::Lines
                } else {
                    Kind::Points
                };
                let set = sets::declaration(&mut b, kind)?;
                self.declare(name, chain, Geometry::Set(set));
                Ok(())
            }
            POINT_SET_CONTINUATION | LINE_SET_CONTINUATION => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                b.u32()?; // the index in its chain
                let Some(&i) = self.by_name.get(&name) else {
                    return Ok(());
                };
                let Some((Geometry::Set(set), _)) = self.clods.get_mut(i) else {
                    return Ok(());
                };
                let read = set.continuation(&mut b);
                self.spent(&b);
                read
            }
            CLOD_BASE | CLOD_PROGRESSIVE => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                b.u32()?; // the index in its chain
                let Some(&i) = self.by_name.get(&name) else {
                    return Ok(());
                };
                let Some((Geometry::Mesh(clod), _)) = self.clods.get_mut(i) else {
                    return Ok(());
                };
                let read = if block.kind == CLOD_BASE {
                    clod.base(&mut b)
                } else {
                    clod.progressive(&mut b)
                };
                let stopped = clod.stopped;
                self.spent(&b);
                match read {
                    // A mesh that stopped draws as far as it read.
                    Err(Error::Malformed(_)) if stopped => Ok(()),
                    other => other,
                }
            }
            MOTION => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                let tracks = motion::read(&mut b, &mut self.keys)?;
                self.spent(&b);
                self.motions.insert(name, tracks);
                Ok(())
            }
            ANIMATION => {
                let mut b = self.bits(block.data);
                b.string()?;
                b.u32()?; // the index in its chain
                let play = motion::modifier(&mut b)?;
                // A node chain holds its node first.
                if let (Some(play), Some(chain)) = (play, chain)
                    && let Some((_, node)) = self.nodes.iter_mut().rev().find(|(n, _)| n == chain)
                {
                    node.play = Some(play);
                }
                Ok(())
            }
            SHADING => {
                let mut b = self.bits(block.data);
                b.string()?;
                b.u32()?; // the index in its chain
                b.u32()?; // which kinds of models it shades
                let lists = b.u32()?;
                let mut shaders = Vec::new();
                for _ in 0..lists {
                    let n = b.u32()?;
                    let mut list = Vec::new();
                    for _ in 0..n {
                        list.push(b.string()?);
                    }
                    shaders.push(list);
                }
                self.shade(chain, shaders);
                Ok(())
            }
            SHADER => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                b.u32()?; // its attributes
                b.f32()?; // the alpha it tests against
                for _ in 0..3 {
                    b.u32()?; // its alpha test, blending and render passes
                }
                let channels = b.u32()?;
                b.u32()?; // the channels of alpha
                let material = b.string()?;
                let texture = if channels & 0xFF != 0 {
                    let coordinates = (channels & 0xFF).trailing_zeros() as usize;
                    let texture = b.string()?;
                    // Its intensity, blending and mode, then the matrix
                    // of its coordinates, used when the mode takes them
                    // as the mesh gives them. A layer cut short keeps
                    // them as they are.
                    let mut transform = || -> Result<[f32; 8]> {
                        b.f32()?;
                        b.u8()?;
                        b.u8()?;
                        b.f32()?;
                        let mode = b.u8()?;
                        let mut m = [0f32; 16];
                        for v in &mut m {
                            *v = b.f32()?;
                        }
                        let t = [m[0], m[1], m[4], m[5], m[8], m[9], m[12], m[13]];
                        Ok(if mode == 0 && t.iter().all(|v| v.is_finite()) {
                            t
                        } else {
                            SAME
                        })
                    };
                    let transform = transform().unwrap_or(SAME);
                    Some(Layer {
                        texture,
                        coordinates,
                        transform,
                    })
                    .filter(|l| !l.texture.is_empty())
                } else {
                    None
                };
                self.shaders.insert(name, Shader { material, texture });
                Ok(())
            }
            MATERIAL => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                let attributes = b.u32()?;
                let mut colors = [[0f32; 3]; 4];
                for c in &mut colors {
                    *c = [b.f32()?, b.f32()?, b.f32()?];
                }
                b.f32()?; // its reflectivity
                let opacity = b.f32()?;
                let [r, g, bl] = if attributes & 0x2 != 0 {
                    colors[1]
                } else {
                    [0.7, 0.7, 0.7]
                };
                let a = if attributes & 0x20 != 0 { opacity } else { 1.0 };
                let color = [r, g, bl, a].map(|c| {
                    if c.is_finite() {
                        c.clamp(0.0, 1.0)
                    } else {
                        1.0
                    }
                });
                self.materials.insert(name, color);
                Ok(())
            }
            TEXTURE => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                b.u32()?; // its height
                b.u32()?; // its width
                b.u8()?; // its kind
                let count = b.u32()?;
                let mut pictures = Pictures::default();
                for _ in 0..count {
                    let compression = b.u8()?;
                    let channels = b.u8()?;
                    let attributes = b.u16()?;
                    let mut beside = Vec::new();
                    if attributes & 1 == 0 {
                        b.u32()?; // its size
                    } else {
                        // A picture in a file beside it, read once the
                        // file is (B-094).
                        let urls = b.u32()?;
                        for _ in 0..urls {
                            let url = b.string()?;
                            if beside.len() < 8 {
                                beside.push(url);
                            }
                        }
                    }
                    pictures
                        .images
                        .push((compression, channels, Vec::new(), beside));
                }
                self.textures.insert(name, pictures);
                Ok(())
            }
            TEXTURE_CONTINUATION => {
                let mut b = self.bits(block.data);
                let name = b.string()?;
                let index = b.u32()?;
                let rest = b.rest();
                self.picture_bytes += rest.len() as u64;
                if self.picture_bytes > limits::FILE_BYTES {
                    return Err(Error::TooLarge);
                }
                if let Some((_, _, bytes, _)) = self
                    .textures
                    .get_mut(&name)
                    .and_then(|t| t.images.get_mut(index as usize))
                {
                    bytes.extend_from_slice(rest);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// A mesh or a set, by its name and that of its chain.
    fn declare(&mut self, name: String, chain: Option<&str>, geometry: Geometry) {
        let i = self.clods.len();
        self.clods.push((geometry, None));
        self.by_name.insert(name, i);
        if let Some(chain) = chain {
            self.by_name.insert(chain.to_owned(), i);
        }
    }

    /// The shaders of a shading modifier, for the node or the mesh of
    /// its chain.
    fn shade(&mut self, chain: Option<&str>, shaders: Shaders) {
        let Some(chain) = chain else {
            return;
        };
        // A node chain holds its node first.
        if let Some((_, node)) = self.nodes.iter_mut().rev().find(|(n, _)| n == chain) {
            node.shading = Some(shaders);
        } else if let Some(&i) = self.by_name.get(chain)
            && let Some((_, shading)) = self.clods.get_mut(i)
        {
            *shading = Some(shaders);
        }
    }

    fn chain(&mut self, data: &[u8]) -> Result<()> {
        let mut b = Bits::new(data, true, 0);
        let name = b.string()?;
        b.u32()?; // its kind
        let attributes = b.u32()?;
        if attributes & 1 != 0 {
            for _ in 0..4 {
                b.f32()?; // a sphere around it
            }
        }
        if attributes & 2 != 0 {
            for _ in 0..6 {
                b.f32()?; // a box around it
            }
        }
        b.align();
        b.u32()?; // how many modifiers it has
        let rest = b.rest();
        for block in blocks(rest)? {
            self.block(&block, Some(&name))?;
        }
        Ok(())
    }
}

/// Reads a node after its name: its parents and, for a model, its mesh.
fn node(b: &mut Bits<'_>, kind: u32) -> Result<Node> {
    let mut node = Node::default();
    let count = b.u32()?;
    for _ in 0..count {
        let parent = b.string()?;
        let mut m = [0.0; 16];
        for v in &mut m {
            *v = f64::from(b.f32()?);
        }
        node.parents.push((parent, m));
    }
    if kind == MODEL {
        node.resource = Some(b.string()?);
        node.visible = b.u32()? != 0;
    }
    Ok(node)
}

/// The matrix of a key of a motion: its scale, then its rotation, then
/// its displacement.
fn key_matrix(key: &motion::Key) -> Matrix {
    let [w, x, y, z] = key.rotation.map(f64::from);
    crate::animation::trs(
        key.displacement.map(f64::from),
        [x, y, z, w],
        key.scale.map(f64::from),
    )
}

/// The scene being made.
struct Builder<'a> {
    file: &'a File,
    /// The first node of each name.
    nodes: HashMap<&'a str, &'a Node>,
    textures: HashMap<String, Option<usize>>,
    /// The normals of each mesh, made once for all its places.
    normals: HashMap<usize, Vec<[[f32; 3]; 3]>>,
    scene: Scene,
    corners: usize,
    visits: usize,
}

impl<'a> Builder<'a> {
    /// The paths of a node to the root of the scene: on each, the node
    /// and those above it, each with where it is in the next.
    fn paths<'n>(
        &mut self,
        name: &'n str,
        depth: usize,
        out: &mut Vec<Vec<(&'n str, Matrix)>>,
    ) -> Result<()>
    where
        'a: 'n,
    {
        self.visits += 1;
        if depth > limits::DEPTH || self.visits > limits::PRIMS {
            return Err(Error::TooLarge);
        }
        let Some(&node) = self.nodes.get(name) else {
            out.push(vec![(name, IDENTITY)]);
            return Ok(());
        };
        if node.parents.is_empty() {
            out.push(vec![(name, IDENTITY)]);
        }
        for (parent, m) in &node.parents {
            if parent.is_empty() {
                out.push(vec![(name, *m)]);
                continue;
            }
            let mut above = Vec::new();
            self.paths(parent, depth + 1, &mut above)?;
            for path in above {
                let mut path = path;
                path.insert(0, (name, *m));
                out.push(path);
            }
        }
        Ok(())
    }

    /// The first track of the motion a node plays, with how fast.
    fn track(&self, name: &str) -> Option<(&'a [motion::Key], f32)> {
        let file = self.file;
        let play = self.nodes.get(name)?.play.as_ref()?;
        let (_, keys) = file.motions.get(&play.motion)?.first()?;
        (!keys.is_empty()).then_some((keys.as_slice(), play.speed))
    }

    /// Where a path places a node at rest: each node of it moved by the
    /// first key of its motion, in its own space.
    fn place(&self, path: &[(&str, Matrix)]) -> Matrix {
        let mut m = IDENTITY;
        for (name, local) in path.iter().rev() {
            let local = match self.track(name).and_then(|(k, _)| k.first()) {
                Some(key) => mul(&key_matrix(key), local),
                None => *local,
            };
            m = mul(&local, &m);
        }
        m
    }

    fn texture(&mut self, name: &str) -> Option<usize> {
        if let Some(&t) = self.textures.get(name) {
            return t;
        }
        let t = self
            .file
            .textures
            .get(name)
            .and_then(|p| {
                // The first picture of the colors; one of alpha alone is
                // left out.
                p.images
                    .iter()
                    .find(|(compression, channels, _, _)| {
                        matches!(compression, 1..=4) && channels & 0x1E != 0
                    })
                    .and_then(|(_, _, bytes, _)| texture::decode(bytes))
            })
            .filter(|_| self.scene.textures.len() < limits::TEXTURES)
            .map(|t: Texture| {
                self.scene.textures.push(t);
                self.scene.textures.len() - 1
            });
        self.textures.insert(name.to_owned(), t);
        t
    }

    /// The material of a shading, the layer of texture coordinates its
    /// texture takes, and how they are moved.
    fn material(
        &mut self,
        shaders: Option<&Shaders>,
        shading: u32,
        textured: bool,
    ) -> (Material, usize, [f32; 8]) {
        let shader = shaders
            .and_then(|s| s.get(shading as usize).or_else(|| s.last()))
            .and_then(|list| list.first())
            .and_then(|name| self.file.shaders.get(name));
        let Some(shader) = shader else {
            return (Material::default(), 0, SAME);
        };
        let mut material = Material::default();
        if let Some(&color) = self.file.materials.get(&shader.material) {
            material.color = color;
            material.translucent = color[3] < 1.0;
        }
        let (layer, transform) = shader
            .texture
            .as_ref()
            .map_or((0, SAME), |l| (l.coordinates, l.transform));
        material.texture = shader
            .texture
            .as_ref()
            .filter(|_| textured)
            .and_then(|l| self.texture(&l.texture));
        (material, layer, transform)
    }

    /// The meshes of a model at a place: one for each shading of its
    /// faces.
    fn draw(&mut self, i: usize, shaders: Option<&Shaders>, m: &Matrix) -> Result<()> {
        let file = self.file;
        let (clod, own) = match file.clods.get(i) {
            Some((Geometry::Mesh(clod), own)) => (clod, own),
            Some((Geometry::Set(set), own)) => {
                return self.draw_set(set, shaders.or(own.as_ref()), m);
            }
            None => return Ok(()),
        };
        let shaders = shaders.or(own.as_ref());
        let m = mul(m, &STAGE);
        let inverse = invert(&m);
        let normals = self
            .normals
            .entry(i)
            .or_insert_with(|| normals(clod))
            .clone();
        let mut meshes: HashMap<u32, Mesh> = HashMap::new();
        let mut order = Vec::new();
        let mut layers: HashMap<u32, (usize, [f32; 8])> = HashMap::new();
        for (fi, face) in clod.faces.iter().enumerate() {
            let Some(shading) = clod.declaration.shadings.get(face.shading as usize) else {
                continue;
            };
            let mut corners = [[0f32; 3]; 3];
            let mut ok = true;
            for (c, &p) in corners.iter_mut().zip(&face.positions) {
                match clod.positions.get(p as usize) {
                    Some(&p) => *c = point(&m, p),
                    None => ok = false,
                }
            }
            // Counted before it is left out, as a face that cannot be
            // drawn costs the time of one that can.
            self.corners += 3;
            if self.corners > limits::CORNERS {
                return Err(Error::TooLarge);
            }
            if !ok || corners.iter().flatten().any(|v| !v.is_finite()) {
                continue;
            }
            if let Entry::Vacant(slot) = meshes.entry(face.shading) {
                order.push(face.shading);
                let (material, layer, transform) = self.material(shaders, face.shading, true);
                layers.insert(face.shading, (layer, transform));
                slot.insert(Mesh {
                    material,
                    ..Mesh::default()
                });
            }
            let Some(mesh) = meshes.get_mut(&face.shading) else {
                continue;
            };
            let (layer, transform) = layers.get(&face.shading).copied().unwrap_or((0, SAME));
            let base = mesh.positions.len() as u32;
            mesh.positions.extend(corners);
            if let (Some(n), Some(inverse)) = (normals.get(fi), inverse.as_ref()) {
                mesh.normals.extend(n.map(|n| unit(normal(inverse, n))));
            }
            if shading.diffuse {
                let colors = face.diffuse.map(|c| {
                    clod.diffuse
                        .get(c as usize)
                        .map_or([1.0; 3], |v| [v[2], v[1], v[0]].map(|x| x.clamp(0.0, 1.0)))
                });
                mesh.colors.extend(colors);
            }
            if (layer as u32) < shading.layers
                && let Some(t) = clod.tex_faces.get(layer).and_then(|t| t.get(fi))
            {
                mesh.uvs.extend(t.map(|c| {
                    clod.tex.get(c as usize).map_or([0.0; 2], |v| {
                        let [u, v] = moved(&transform, *v);
                        [u, 1.0 - v]
                    })
                }));
            }
            mesh.triangles.push([base, base + 1, base + 2]);
        }
        for shading in order {
            let Some(mut mesh) = meshes.remove(&shading) else {
                continue;
            };
            let count = mesh.positions.len();
            if mesh.normals.len() != count {
                mesh.normals.clear();
            }
            if mesh.colors.len() != count {
                mesh.colors.clear();
            }
            if mesh.uvs.len() != count {
                mesh.uvs.clear();
            }
            if mesh.material.texture.is_none() {
                mesh.uvs.clear();
            }
            self.scene.meshes.push(mesh);
        }
        Ok(())
    }
}

impl Builder<'_> {
    /// The joints of a path, from the root, each node moved by its
    /// motion in its own space; gives the last.
    fn joints(
        &self,
        path: &[(&str, Matrix)],
        joints: &mut Vec<Joint>,
        tracks: &mut Vec<Track>,
    ) -> Result<usize> {
        joints.push(Joint {
            parent: None,
            rest: Local::Matrix(STAGE),
        });
        for (name, local) in path.iter().rev() {
            joints.push(Joint {
                parent: Some(joints.len() - 1),
                rest: Local::Matrix(*local),
            });
            let Some((keys, speed)) = self.track(name) else {
                continue;
            };
            if joints.len() > limits::PRIMS {
                return Err(Error::TooLarge);
            }
            let Some(first) = keys.first() else {
                continue;
            };
            let [w, x, y, z] = first.rotation.map(f64::from);
            let joint = joints.len();
            joints.push(Joint {
                parent: Some(joint - 1),
                rest: Local::Trs {
                    t: first.displacement.map(f64::from),
                    r: [x, y, z, w],
                    s: first.scale.map(f64::from),
                },
            });
            // The keys in time, each after the one before, from the start
            // of the motion.
            let start = first.time;
            let mut kept: Vec<&motion::Key> = Vec::new();
            for key in keys {
                let finite = key.time.is_finite()
                    && key.displacement.iter().all(|v| v.is_finite())
                    && key.rotation.iter().all(|v| v.is_finite())
                    && key.scale.iter().all(|v| v.is_finite());
                if finite && kept.last().is_none_or(|k| key.time > k.time) {
                    kept.push(key);
                }
            }
            let times: Vec<f32> = kept.iter().map(|k| (k.time - start) / speed).collect();
            if times.iter().any(|t| !t.is_finite()) {
                continue;
            }
            for (path, values) in [
                (
                    Path::Translation,
                    kept.iter().flat_map(|k| k.displacement).collect::<Vec<_>>(),
                ),
                (
                    Path::Rotation,
                    kept.iter()
                        .flat_map(|k| {
                            let [w, x, y, z] = k.rotation;
                            [x, y, z, w]
                        })
                        .collect(),
                ),
                (Path::Scale, kept.iter().flat_map(|k| k.scale).collect()),
            ] {
                tracks.push(Track {
                    joint,
                    path,
                    interpolation: Interpolation::Linear,
                    times: times.clone(),
                    values,
                });
            }
        }
        Ok(joints.len() - 1)
    }

    /// The lines or points of a set at a place: a mesh for each shading,
    /// with no light and no texture (B-094).
    fn draw_set(&mut self, set: &Set, shaders: Option<&Shaders>, m: &Matrix) -> Result<()> {
        let m = mul(m, &STAGE);
        let mut meshes: HashMap<u32, Mesh> = HashMap::new();
        let mut order = Vec::new();
        let items: Vec<(Vec<u32>, u32, Option<Vec<u32>>)> = match set.kind {
            Kind::Lines => set
                .lines
                .iter()
                .map(|l| {
                    (
                        l.positions.to_vec(),
                        l.shading,
                        l.diffuse.map(|d| d.to_vec()),
                    )
                })
                .collect(),
            Kind::Points => set
                .points
                .iter()
                .map(|p| (vec![p.position], p.shading, p.diffuse.map(|d| vec![d])))
                .collect(),
        };
        for (positions, shading, diffuse) in items {
            self.corners += positions.len();
            if self.corners > limits::CORNERS {
                return Err(Error::TooLarge);
            }
            let Some(corners) = positions
                .iter()
                .map(|&p| set.positions.get(p as usize).map(|&p| point(&m, p)))
                .collect::<Option<Vec<_>>>()
                .filter(|c| c.iter().flatten().all(|v| v.is_finite()))
            else {
                continue;
            };
            if let Entry::Vacant(slot) = meshes.entry(shading) {
                order.push(shading);
                let (material, _, _) = self.material(shaders, shading, false);
                slot.insert(Mesh {
                    material,
                    ..Mesh::default()
                });
            }
            let Some(mesh) = meshes.get_mut(&shading) else {
                continue;
            };
            let base = mesh.positions.len() as u32;
            mesh.positions.extend(&corners);
            if set
                .shadings
                .get(shading as usize)
                .is_some_and(|s| s.diffuse)
                && let Some(diffuse) = diffuse
            {
                mesh.colors.extend(diffuse.iter().map(|&c| {
                    set.diffuse
                        .get(c as usize)
                        .map_or([1.0; 3], |v| [v[2], v[1], v[0]].map(|x| x.clamp(0.0, 1.0)))
                }));
            }
            match set.kind {
                Kind::Lines => mesh.lines.push([base, base + 1]),
                Kind::Points => mesh.points.push(base),
            }
        }
        for shading in order {
            let Some(mut mesh) = meshes.remove(&shading) else {
                continue;
            };
            if mesh.colors.len() != mesh.positions.len() {
                mesh.colors.clear();
            }
            self.scene.meshes.push(mesh);
        }
        Ok(())
    }
}

/// The normal at each corner of each face: those the base mesh gives,
/// or else the average of those of the faces at its position that do not
/// make an edge with it, each as large as its face.
fn normals(clod: &Clod) -> Vec<[[f32; 3]; 3]> {
    if !clod.file_normals.is_empty() && clod.file_normals.len() == clod.faces.len() {
        let given: Vec<_> = clod.file_normals.iter().map(|f| f.map(unit)).collect();
        if given.iter().flatten().all(|n| *n != [0.0; 3]) {
            return given;
        }
    }
    let crease = if (-1.0..1.0).contains(&clod.declaration.crease) {
        clod.declaration.crease
    } else {
        0.7
    };
    let face_normal = |f: &clod::Face| -> Option<[f32; 3]> {
        let [a, b, c] = f.positions.map(|p| clod.positions.get(p as usize).copied());
        let (a, b, c) = (a?, b?, c?);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        Some([
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ])
    };
    let raw: Vec<[f32; 3]> = clod
        .faces
        .iter()
        .map(|f| face_normal(f).unwrap_or_default())
        .collect();
    let units: Vec<[f32; 3]> = raw.iter().map(|n| unit(*n)).collect();
    clod.faces
        .iter()
        .enumerate()
        .map(|(fi, f)| {
            let own = units.get(fi).copied().unwrap_or_default();
            f.positions.map(|p| {
                let around = clod.around(p);
                // A position with very many faces is drawn flat, against
                // a file made to take long.
                if around.len() > 64 {
                    return own;
                }
                let mut sum = [0f32; 3];
                for &g in around {
                    let (Some(n), Some(u)) = (raw.get(g as usize), units.get(g as usize)) else {
                        continue;
                    };
                    let dot = u[0] * own[0] + u[1] * own[1] + u[2] * own[2];
                    if dot >= crease {
                        for (s, x) in sum.iter_mut().zip(n) {
                            *s += x;
                        }
                    }
                }
                let n = unit(sum);
                if n == [0.0; 3] { own } else { n }
            })
        })
        .collect()
}

/// A vector made of length one, or nothing when it has none.
fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 0.0 && length.is_finite() {
        v.map(|c| c / length)
    } else {
        [0.0; 3]
    }
}

/// The file beside a U3D that a name gives: one by its path from the
/// U3D, or by its name alone for one by a path from elsewhere, a URL or
/// a path of a disk.
fn beside(name: &str, files: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if !name.contains(':') && !name.starts_with('/') && !name.starts_with('\\') {
        return files(name);
    }
    let last = name.rsplit(['/', '\\']).next()?;
    (!last.is_empty()).then(|| files(last)).flatten()
}

impl File {
    /// Reads the blocks of a file, and of those it names, into this one.
    fn load(
        &mut self,
        bytes: &[u8],
        files: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        depth: usize,
    ) -> Result<()> {
        if !is_u3d(bytes) {
            return Err(Error::Unknown);
        }
        let blocks = blocks(bytes)?;
        let header = blocks
            .first()
            .filter(|b| b.kind == HEADER)
            .ok_or_else(|| malformed("a U3D file with no header"))?;
        let mut h = Bits::new(header.data, true, 0);
        h.u16()?; // its version
        h.u16()?;
        let profile = h.u32()?;
        let plain = std::mem::replace(&mut self.plain, profile & NO_COMPRESSION != 0);
        for block in blocks.iter().skip(1) {
            if block.kind == FILE_REFERENCE {
                self.reference(block.data, files, depth)?;
            } else {
                self.block(block, None)?;
            }
        }
        self.plain = plain;
        Ok(())
    }

    /// A file named by this one (B-094): its nodes, resources and
    /// motions join those of this file, its world hung from the node of
    /// the alias. Its filters and its policy for names that collide are
    /// left: all it holds is taken, by the names it gives.
    fn reference(
        &mut self,
        data: &[u8],
        files: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        depth: usize,
    ) -> Result<()> {
        let mut b = self.bits(data);
        b.string()?; // its scope
        let attributes = b.u32()?;
        if attributes & 1 != 0 {
            for _ in 0..4 {
                b.f32()?; // a sphere around it
            }
        }
        if attributes & 2 != 0 {
            for _ in 0..6 {
                b.f32()?; // a box around it
            }
        }
        let count = b.u32()?;
        let mut urls = Vec::new();
        for _ in 0..count {
            let url = b.string()?;
            if urls.len() < 8 {
                urls.push(url);
            }
        }
        let filters = b.u32()?;
        for _ in 0..filters {
            match b.u8()? {
                0 => {
                    b.string()?;
                }
                1 => {
                    b.u32()?;
                }
                _ => {}
            }
        }
        b.u8()?; // its policy for names that collide
        let alias = b.string()?;
        if depth >= REFERENCE_DEPTH || self.references >= REFERENCES {
            return Ok(());
        }
        let Some(bytes) = urls
            .iter()
            .find_map(|u| beside(u, files).filter(|b| is_u3d(b)))
        else {
            return Ok(());
        };
        self.references += 1;
        self.picture_bytes += bytes.len() as u64;
        if self.picture_bytes > limits::FILE_BYTES {
            return Err(Error::TooLarge);
        }
        let first = self.nodes.len();
        self.load(&bytes, files, depth + 1)?;
        // Its world is the node of the alias.
        if !alias.is_empty() {
            for (_, node) in self.nodes.iter_mut().skip(first) {
                for (parent, _) in &mut node.parents {
                    if parent.is_empty() {
                        parent.clone_from(&alias);
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads the pictures of textures that are in files beside the U3D.
    fn pictures_beside(&mut self, files: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<()> {
        for pictures in self.textures.values_mut() {
            for (_, _, bytes, urls) in &mut pictures.images {
                if !bytes.is_empty() {
                    continue;
                }
                if let Some(found) = urls.iter().find_map(|u| beside(u, files)) {
                    self.picture_bytes += found.len() as u64;
                    if self.picture_bytes > limits::FILE_BYTES {
                        return Err(Error::TooLarge);
                    }
                    *bytes = found;
                }
            }
        }
        Ok(())
    }
}

/// Reads a U3D file, with the files it names beside it: `files` gives
/// the bytes of one by its path from the U3D.
pub(crate) fn read(bytes: &[u8], files: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<Scene> {
    let mut file = File::default();
    file.load(bytes, files, 0)?;
    file.pictures_beside(files)?;
    let mut nodes = HashMap::new();
    for (name, node) in &file.nodes {
        nodes.entry(name.as_str()).or_insert(node);
    }
    let mut builder = Builder {
        file: &file,
        nodes,
        textures: HashMap::new(),
        normals: HashMap::new(),
        scene: Scene::default(),
        corners: 0,
        visits: 0,
    };
    let mut drawn = false;
    // The nodes, joints of the animation when one moves (B-094): each
    // path to the root its own, Z up turned Y up at the root.
    let mut joints: Vec<Joint> = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();
    let mut mesh_joints: Vec<MeshJoint> = Vec::new();
    for (name, node) in &file.nodes {
        let Some(resource) = node.resource.as_ref().filter(|_| node.visible) else {
            continue;
        };
        let Some(&i) = file.by_name.get(resource) else {
            continue;
        };
        let mut paths = Vec::new();
        builder.paths(name, 0, &mut paths)?;
        for path in paths {
            let m = builder.place(&path);
            let first = builder.scene.meshes.len();
            builder.draw(i, node.shading.as_ref(), &m)?;
            drawn = true;
            let moves = path.iter().any(|(n, _)| builder.track(n).is_some());
            let joint = if moves {
                Some(builder.joints(&path, &mut joints, &mut tracks)?)
            } else {
                None
            };
            mesh_joints.resize(first, None);
            mesh_joints.resize(builder.scene.meshes.len(), joint.map(|j| (j, false)));
        }
    }
    if !tracks.is_empty() {
        mesh_joints.resize(builder.scene.meshes.len(), None);
        let deforms = vec![None; builder.scene.meshes.len()];
        builder.scene.animation =
            Animation::new(joints, tracks, &mesh_joints, &builder.scene.meshes, deforms);
    }
    // A file of meshes with no model that shows them draws each once.
    if !drawn && !file.nodes.iter().any(|(_, n)| n.resource.is_some()) {
        for i in 0..file.clods.len() {
            builder.draw(i, None, &IDENTITY)?;
        }
    }
    Ok(builder.scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_090_texture_coordinates_are_moved_by_their_layer() {
        assert_eq!(moved(&SAME, [0.25, 0.5, 0.0, 1.0]), [0.25, 0.5]);
        // Twice as many repeats across, moved a half up by the fourth
        // component; coordinates whose fourth is 0 are not moved.
        let t = [2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.5];
        assert_eq!(moved(&t, [0.25, 0.5, 0.0, 1.0]), [0.5, 1.0]);
        assert_eq!(moved(&t, [0.25, 0.5, 0.0, 0.0]), [0.5, 0.5]);
        // A quarter turn.
        let t = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(moved(&t, [1.0, 0.0, 0.0, 1.0]), [0.0, 1.0]);
    }
}

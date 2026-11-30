// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The meshes of U3D (ECMA-363, clause 9.6.1): a mesh of continuous level
//! of detail, declared with how many of each thing it may hold, then
//! given as a base mesh of plain numbers, a progression of resolutions,
//! or both. Each resolution splits a position of those before into two:
//! it says which faces it adds, which faces move to the new position,
//! the colors and the texture coordinates of their corners, and where the
//! new position is, each as a difference from what the positions near it
//! predict. Reading it all gives the mesh at its full detail.
//!
//! The normals of a base mesh are kept for its faces while no
//! progression changes it; those of a progression are read past, as the
//! shading made of the faces does as well; the colors of the specular light are read past
//! too, as a model on a page has no use for them.

use super::bits::Bits;
use crate::{Error, Result, limits, malformed};

/// How many steps of the work of the sets of positions and faces a file
/// may take, against a file made to take forever.
const WORK: u64 = 1 << 31;
/// The most texture layers of a shading, as many as the decoder of
/// reference holds.
const LAYERS: u32 = 8;

const STATIC: u32 = 0x400;
const LOCAL: u32 = 2;

/// What the faces of a shading have: colors at their corners, and how
/// many layers of texture coordinates.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shading {
    pub(super) diffuse: bool,
    pub(super) specular: bool,
    pub(super) layers: u32,
}

/// The declaration of a mesh.
#[derive(Debug, Default)]
pub(super) struct Declaration {
    exclude_normals: bool,
    faces: u32,
    positions: u32,
    diffuse: u32,
    tex: u32,
    pub(super) shadings: Vec<Shading>,
    /// What one step of a position, a texture coordinate and a color is
    /// worth.
    quant_position: f32,
    quant_tex: f32,
    quant_diffuse: f32,
    quant_specular: f32,
    /// Under what cosine the normals of two faces that meet make an edge.
    pub(super) crease: f32,
}

/// A face, by the indices of its corners: its positions, its colors and
/// its texture coordinates of the first layer.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Face {
    pub(super) positions: [u32; 3],
    pub(super) shading: u32,
    pub(super) diffuse: [u32; 3],
}

/// A set of numbers, as the decoder of reference keeps it: its members
/// are taken by their place from the greatest down.
#[derive(Clone, Debug, Default)]
struct Set(Vec<u32>);

impl Set {
    fn insert(&mut self, v: u32, work: &mut u64) {
        *work += self.0.len() as u64 / 8 + 1;
        if let Err(i) = self.0.binary_search(&v) {
            self.0.insert(i, v);
        }
    }

    fn remove(&mut self, v: u32, work: &mut u64) {
        *work += self.0.len() as u64 / 8 + 1;
        if let Ok(i) = self.0.binary_search(&v) {
            self.0.remove(i);
        }
    }

    fn contains(&self, v: u32) -> bool {
        self.0.binary_search(&v).is_ok()
    }

    /// The member at a place, from the greatest down.
    fn nth(&self, i: u32) -> Result<u32> {
        self.0
            .len()
            .checked_sub(i as usize + 1)
            .and_then(|k| self.0.get(k).copied())
            .ok_or_else(|| malformed("a U3D index past its set"))
    }

    fn descending(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().rev().copied()
    }
}

/// What is read of a resolution and done once it is all read.
enum Update {
    Position(usize, usize, u32),
    Diffuse(usize, usize, u32),
    Tex(usize, usize, usize, u32),
}

/// A mesh, as far as it is read.
#[derive(Debug, Default)]
pub(super) struct Clod {
    pub(super) declaration: Declaration,
    pub(super) positions: Vec<[f32; 3]>,
    /// The colors, as blue, green, red and alpha, as the decoder of
    /// reference keeps them.
    pub(super) diffuse: Vec<[f32; 4]>,
    pub(super) tex: Vec<[f32; 4]>,
    pub(super) faces: Vec<Face>,
    /// The texture coordinates of the corners of each face, by layer.
    pub(super) tex_faces: Vec<Vec<[u32; 3]>>,
    /// The faces at each position.
    adjacency: Vec<Set>,
    prev_diffuse: [u32; 3],
    prev_tex: [u32; 3],
    work: u64,
    /// A progression that did not read stops the mesh where it was.
    pub(super) stopped: bool,
    /// The normals that the base mesh gives at the corners of each of its
    /// faces, while no progression has changed it.
    pub(super) file_normals: Vec<[[f32; 3]; 3]>,
}

/// Reads a declaration, after its name and the index of its chain.
pub(super) fn declaration(b: &mut Bits<'_>) -> Result<Declaration> {
    let attributes = b.u32()?;
    let faces = b.u32()?;
    let positions = b.u32()?;
    let _normals = b.u32()?;
    let diffuse = b.u32()?;
    let _specular = b.u32()?;
    let tex = b.u32()?;
    if faces as usize > limits::TRIANGLES || positions as usize > limits::CORNERS {
        return Err(Error::TooLarge);
    }
    let count = b.u32()?;
    let mut shadings = Vec::new();
    for _ in 0..count {
        let a = b.u32()?;
        let layers = b.u32()?;
        if layers > LAYERS {
            return Err(malformed("a U3D shading of more than eight layers"));
        }
        for _ in 0..layers {
            b.u32()?; // the dimensions of the coordinates
        }
        b.u32()?; // the material it had
        shadings.push(Shading {
            diffuse: a & 1 != 0,
            specular: a & 2 != 0,
            layers,
        });
    }
    b.u32()?; // the least resolution
    b.u32()?; // the greatest
    for _ in 0..3 {
        b.u32()?; // the qualities
    }
    let quant_position = b.f32()?;
    let _quant_normal = b.f32()?;
    let quant_tex = b.f32()?;
    let quant_diffuse = b.f32()?;
    let quant_specular = b.f32()?;
    let crease = b.f32()?;
    Ok(Declaration {
        exclude_normals: attributes & 1 != 0,
        faces,
        positions,
        diffuse,
        tex,
        shadings,
        quant_position,
        quant_tex,
        quant_diffuse,
        quant_specular,
        crease,
    })
}

/// Adds a difference of signs and magnitudes to a prediction.
fn differ<const N: usize>(signs: u32, mags: [u32; N], q: f32, predicted: [f32; N]) -> [f32; N] {
    let mut out = predicted;
    for (k, (o, m)) in out.iter_mut().zip(mags).enumerate() {
        let d = q * m as f32;
        *o += if signs & (1 << k) != 0 { -d } else { d };
    }
    out
}

fn average<const N: usize>(values: impl Iterator<Item = [f32; N]>) -> [f32; N] {
    let mut sum = [0.0; N];
    let mut n = 0;
    for v in values {
        for (s, x) in sum.iter_mut().zip(v) {
            *s += x;
        }
        n += 1;
    }
    if n > 0 {
        sum.map(|s| s / n as f32)
    } else {
        sum
    }
}

impl Clod {
    pub(super) fn new(declaration: Declaration) -> Self {
        let layers = declaration
            .shadings
            .iter()
            .map(|s| s.layers)
            .max()
            .unwrap_or(0);
        Self {
            tex_faces: vec![Vec::new(); layers as usize],
            declaration,
            ..Self::default()
        }
    }

    fn shading(&self, id: u32) -> Result<Shading> {
        self.declaration
            .shadings
            .get(id as usize)
            .copied()
            .ok_or_else(|| malformed("a U3D face of a shading that is not declared"))
    }

    fn spend(&mut self, work: u64) -> Result<()> {
        self.work += work;
        if self.work > WORK {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    fn faces_at(&self, p: u32) -> Set {
        self.adjacency.get(p as usize).cloned().unwrap_or_default()
    }

    fn adjoin(&mut self, p: u32, face: u32) -> Result<()> {
        let p = p as usize;
        if p >= self.adjacency.len() {
            // The position being added is the last one there may be.
            if p > self.positions.len() {
                return Err(malformed("a U3D face past the positions of its mesh"));
            }
            self.adjacency.resize_with(p + 1, Set::default);
        }
        let mut work = 0;
        if let Some(set) = self.adjacency.get_mut(p) {
            set.insert(face, &mut work);
        }
        self.spend(work)
    }

    fn unjoin(&mut self, p: u32, face: u32) -> Result<()> {
        let mut work = 0;
        if let Some(set) = self.adjacency.get_mut(p as usize) {
            set.remove(face, &mut work);
        }
        self.spend(work)
    }

    /// The positions of the corners of some faces.
    fn positions_of(&mut self, faces: &Set) -> Result<Set> {
        let mut out = Set::default();
        let mut work = 0;
        for f in faces.descending() {
            if let Some(face) = self.faces.get(f as usize) {
                for p in face.positions {
                    out.insert(p, &mut work);
                }
            }
        }
        self.spend(work)?;
        Ok(out)
    }

    /// The corner of a face at a position.
    fn corner(&self, face: u32, p: u32) -> Result<usize> {
        self.faces
            .get(face as usize)
            .and_then(|f| f.positions.iter().position(|&q| q == p))
            .ok_or_else(|| malformed("a U3D face not at its position"))
    }

    /// The colors, or the texture coordinates of a layer, at the corners
    /// of the faces at a position.
    fn attributes_at(&mut self, p: u32, layer: Option<usize>) -> Result<Set> {
        let mut out = Set::default();
        let mut work = 0;
        let faces = self.faces_at(p);
        for f in faces.descending() {
            let Some(face) = self.faces.get(f as usize) else {
                continue;
            };
            let shading = self.shading(face.shading)?;
            let Some(k) = face.positions.iter().position(|&q| q == p) else {
                continue;
            };
            let value = match layer {
                None if shading.diffuse => face.diffuse.get(k).copied(),
                Some(l) if (l as u32) < shading.layers => self
                    .tex_faces
                    .get(l)
                    .and_then(|t| t.get(f as usize))
                    .and_then(|c| c.get(k).copied()),
                _ => None,
            };
            if let Some(v) = value {
                out.insert(v, &mut work);
            }
        }
        self.spend(work)?;
        Ok(out)
    }

    fn push_face(&mut self, face: Face, tex: &[[u32; 3]]) -> Result<u32> {
        if self.faces.len() >= self.declaration.faces as usize {
            return Err(malformed("more U3D faces than its mesh declares"));
        }
        let i = self.faces.len() as u32;
        self.faces.push(face);
        for (l, layer) in self.tex_faces.iter_mut().enumerate() {
            layer.push(tex.get(l).copied().unwrap_or_default());
        }
        Ok(i)
    }

    /// Reads a base mesh, after its name and the index of its chain.
    pub(super) fn base(&mut self, b: &mut Bits<'_>) -> Result<()> {
        if !self.positions.is_empty() || !self.faces.is_empty() {
            return Err(malformed("a second U3D base mesh"));
        }
        let d = &self.declaration;
        let faces = b.u32()?;
        let positions = b.u32()?;
        let normals = b.u32()?;
        let diffuse = b.u32()?;
        let specular = b.u32()?;
        let tex = b.u32()?;
        if faces > d.faces || positions > d.positions || diffuse > d.diffuse || tex > d.tex {
            return Err(malformed("a U3D base mesh larger than its mesh"));
        }
        let exclude_normals = d.exclude_normals;
        for _ in 0..positions {
            self.positions.push([b.f32()?, b.f32()?, b.f32()?]);
        }
        // As many as the block holds, each read before it is kept.
        let mut given = Vec::new();
        for _ in 0..normals {
            given.push([b.f32()?, b.f32()?, b.f32()?]);
        }
        for _ in 0..diffuse {
            let [r, g, bl, a] = [b.f32()?, b.f32()?, b.f32()?, b.f32()?];
            self.diffuse.push([bl, g, r, a]);
        }
        for _ in 0..specular {
            for _ in 0..4 {
                b.f32()?;
            }
        }
        for _ in 0..tex {
            self.tex.push([b.f32()?, b.f32()?, b.f32()?, b.f32()?]);
        }
        for _ in 0..faces {
            let shading_id = b.cu32(1)?;
            let shading = self.shading(shading_id)?;
            let mut face = Face {
                shading: shading_id,
                ..Face::default()
            };
            let mut texes = [[0u32; 3]; LAYERS as usize];
            let mut corner_normals = [None; 3];
            for k in 0..3 {
                let p = b.cu32(STATIC + positions)?;
                if p >= positions {
                    return Err(malformed("a U3D face past the positions of its mesh"));
                }
                if let Some(slot) = face.positions.get_mut(k) {
                    *slot = p;
                }
                if !exclude_normals {
                    let n = b.cu32(STATIC + normals)?;
                    if let Some(slot) = corner_normals.get_mut(k) {
                        *slot = given.get(n as usize).copied();
                    }
                }
                if shading.diffuse {
                    let c = b.cu32(STATIC + diffuse)?;
                    if let Some(slot) = face.diffuse.get_mut(k) {
                        *slot = c;
                    }
                }
                if shading.specular {
                    b.cu32(STATIC + specular)?;
                }
                for layer in texes.iter_mut().take(shading.layers as usize) {
                    let t = b.cu32(STATIC + tex)?;
                    if let Some(slot) = layer.get_mut(k) {
                        *slot = t;
                    }
                }
            }
            let i = self.push_face(face, &texes)?;
            for p in face.positions {
                self.adjoin(p, i)?;
            }
            if let [Some(a), Some(b), Some(c)] = corner_normals {
                self.file_normals.push([a, b, c]);
            }
        }
        // The normals are kept only when each corner has one.
        if self.file_normals.len() != self.faces.len() {
            self.file_normals = Vec::new();
        }
        Ok(())
    }

    /// Reads a progression, after its name and the index of its chain. A
    /// progression that does not read all keeps the resolutions read
    /// before, and stops the mesh there.
    pub(super) fn progressive(&mut self, b: &mut Bits<'_>) -> Result<()> {
        if self.stopped {
            return Ok(());
        }
        // Each progression predicts the corners of its first faces from
        // none before, as the encoder of reference writes them.
        self.prev_diffuse = [0; 3];
        self.prev_tex = [0; 3];
        let start = b.u32()?;
        let end = b.u32()?;
        if start as usize != self.positions.len() || end > self.declaration.positions {
            return Err(malformed(
                "a U3D progression out of the resolutions of its mesh",
            ));
        }
        if end > start {
            // The normals of the base mesh are not those of what it
            // becomes.
            self.file_normals = Vec::new();
        }
        for r in start..end {
            let faces = self.faces.len();
            let diffuse = self.diffuse.len();
            let tex = self.tex.len();
            match self.resolution(b, r) {
                Ok(()) => {}
                Err(Error::TooLarge) => return Err(Error::TooLarge),
                Err(e) => {
                    self.stopped = true;
                    if self.positions.len() as u32 <= r {
                        self.faces.truncate(faces);
                        for layer in &mut self.tex_faces {
                            layer.truncate(faces);
                        }
                        self.diffuse.truncate(diffuse);
                        self.tex.truncate(tex);
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Reads a new color or texture coordinate, by how it differs from
    /// the average of those at a position.
    fn new_values(
        &mut self,
        b: &mut Bits<'_>,
        count: u32,
        predicted: [f32; 4],
        sign: u32,
        mags: u32,
        q: f32,
    ) -> Result<Vec<[f32; 4]>> {
        let mut out = Vec::new();
        for _ in 0..count {
            let signs = b.cu8(sign)?;
            let m = [
                b.cu32(mags)?,
                b.cu32(mags + 1)?,
                b.cu32(mags + 2)?,
                b.cu32(mags + 3)?,
            ];
            out.push(differ(signs, m, q, predicted));
        }
        Ok(out)
    }

    /// A new index of an attribute of the corner of a moved face:
    /// none when it keeps its own.
    fn change(
        b: &mut Bits<'_>,
        contexts: u32,
        base: usize,
        local: &dyn Fn(u32) -> Result<u32>,
    ) -> Result<Option<u32>> {
        if b.cu8(contexts)? != 1 {
            return Ok(None);
        }
        let kind = b.cu8(contexts + 1)?;
        Ok(Some(match kind {
            1 => b.cu32(contexts + 2)?.wrapping_add(base as u32),
            2 => local(b.cu32(contexts + 3)?)?,
            _ => b.cu32(contexts + 4)?,
        }))
    }

    /// The indices of an attribute at the corners of a new face: at the
    /// split position, at the new one and at the third.
    fn corners(
        b: &mut Bits<'_>,
        contexts: [u32; 4],
        prev: [u32; 3],
        split: Option<&Set>,
        third: Option<&Set>,
    ) -> Result<[u32; 3]> {
        let [dup, kind, local, global] = contexts;
        let flags = b.cu8(dup)?;
        let mut out = prev;
        for (k, o) in out.iter_mut().enumerate() {
            if flags & (1 << k) != 0 {
                continue;
            }
            let set = if k == 2 { third } else { split };
            *o = if b.cu8(kind)? == LOCAL {
                let i = b.cu32(local)?;
                set.map_or(Ok(0), |s| s.nth(i))?
            } else {
                b.cu32(global)?
            };
        }
        Ok(out)
    }

    fn resolution(&mut self, b: &mut Bits<'_>, r: u32) -> Result<()> {
        let split = b.cu32(STATIC + r)?;
        if r > 0 && split >= r {
            return Err(malformed("a U3D split of a position yet to come"));
        }
        let split_faces = self.faces_at(split);
        let mut third_set = self.positions_of(&split_faces)?;
        let mut work = 0;
        third_set.remove(split, &mut work);

        // New colors and texture coordinates.
        let diffuse_base = self.diffuse.len();
        let count = b.cu16(99)?;
        if count > 0 {
            let at = self.attributes_at(split, None)?;
            let predicted = average(
                at.descending()
                    .filter_map(|i| self.diffuse.get(i as usize).copied()),
            );
            let q = self.declaration.quant_diffuse;
            let new = self.new_values(b, count, predicted, 100, 60, q)?;
            if self.diffuse.len() + new.len() > self.declaration.diffuse as usize {
                return Err(malformed("more U3D colors than its mesh declares"));
            }
            self.diffuse.extend(new);
        }
        let count = b.cu16(101)?;
        let q = self.declaration.quant_specular;
        self.new_values(b, count, [0.0; 4], 102, 60, q)?;
        let tex_base = self.tex.len();
        let count = b.cu16(123)?;
        if count > 0 {
            let at = self.attributes_at(split, Some(0))?;
            let predicted = average(
                at.descending()
                    .filter_map(|i| self.tex.get(i as usize).copied()),
            );
            let q = self.declaration.quant_tex;
            let new = self.new_values(b, count, predicted, 103, 33, q)?;
            if self.tex.len() + new.len() > self.declaration.tex as usize {
                return Err(malformed(
                    "more U3D texture coordinates than its mesh declares",
                ));
            }
            self.tex.extend(new);
        }

        // New faces.
        let new_faces = b.cu32(1)?;
        if self.faces.len() + new_faces as usize > self.declaration.faces as usize {
            return Err(malformed("more U3D faces than its mesh declares"));
        }
        let first_new = self.faces.len();
        let (mut left, mut right) = (Set::default(), Set::default());
        for _ in 0..new_faces {
            let shading = b.cu32(65)?;
            self.shading(shading)?;
            let orientation = b.cu8(2)?;
            let third = if b.cu8(3)? == 1 {
                third_set.nth(b.cu32(4)?)?
            } else {
                let g = b.cu32(STATIC + r)?;
                if g >= r {
                    return Err(malformed("a U3D face at a position yet to come"));
                }
                third_set.insert(g, &mut work);
                g
            };
            let positions = match orientation {
                1 => {
                    left.insert(third, &mut work);
                    [split, r, third]
                }
                2 => {
                    right.insert(third, &mut work);
                    [r, split, third]
                }
                _ => return Err(malformed("a U3D face of no orientation")),
            };
            self.push_face(
                Face {
                    positions,
                    shading,
                    diffuse: [0; 3],
                },
                &[],
            )?;
        }
        self.spend(work)?;

        // Which faces at the split position move to the new one.
        let (mut move_faces, mut moved, mut stayed) =
            (Set::default(), Set::default(), Set::default());
        let mut work = 0;
        for f in split_faces.descending() {
            let k = self.corner(f, split)?;
            let face = self
                .faces
                .get(f as usize)
                .map(|f| f.positions)
                .unwrap_or_default();
            let next = face.get((k + 1) % 3).copied().unwrap_or(split);
            let after = face.get((k + 2) % 3).copied().unwrap_or(split);
            let mut prediction = if right.contains(next) {
                1
            } else if right.contains(after) || left.contains(next) {
                2
            } else if left.contains(after) {
                1
            } else {
                0
            };
            if prediction == 0 {
                if face.iter().any(|&p| moved.contains(p)) {
                    prediction = 3;
                } else if face.iter().any(|&p| stayed.contains(p)) {
                    prediction = 4;
                }
            }
            let into = if b.cu8(15 + prediction)? == 1 {
                move_faces.insert(f, &mut work);
                &mut moved
            } else {
                &mut stayed
            };
            for p in face {
                into.insert(p, &mut work);
            }
            into.remove(split, &mut work);
        }
        self.spend(work)?;

        // The corners of the moved faces at the split position.
        let mut updates = Vec::new();
        let split_diffuse = self.attributes_at(split, None)?;
        let mut split_tex = Vec::new();
        for l in 0..self.tex_faces.len() {
            split_tex.push(self.attributes_at(split, Some(l))?);
        }
        for f in move_faces.descending() {
            let k = self.corner(f, split)?;
            let fi = f as usize;
            updates.push(Update::Position(fi, k, r));
            let shading_id = self.faces.get(fi).map_or(0, |f| f.shading);
            let shading = self.shading(shading_id)?;
            if shading.diffuse
                && let Some(v) = Self::change(b, 104, diffuse_base, &|i| split_diffuse.nth(i))?
            {
                updates.push(Update::Diffuse(fi, k, v));
            }
            if shading.specular {
                Self::change(b, 109, 0, &|_| Ok(0))?;
            }
            for l in 0..shading.layers as usize {
                let set = split_tex.get(l).cloned().unwrap_or_default();
                if let Some(v) = Self::change(b, 114, tex_base, &|i| set.nth(i))? {
                    updates.push(Update::Tex(l, fi, k, v));
                }
            }
        }

        // The colors and texture coordinates of the new faces.
        for fi in first_new..self.faces.len() {
            let Some(&face) = self.faces.get(fi) else {
                continue;
            };
            let shading = self.shading(face.shading)?;
            let third = face.positions[2];
            // A left face has the split position first, a right one
            // second; the new one is the other.
            let left = face.positions[0] == split;
            let order = |[s, n, t]: [u32; 3]| if left { [s, n, t] } else { [n, s, t] };
            if shading.diffuse {
                let third_set = self.attributes_at(third, None)?;
                let v = Self::corners(
                    b,
                    [56, 55, 119, 120],
                    self.prev_diffuse,
                    Some(&split_diffuse),
                    Some(&third_set),
                )?;
                self.prev_diffuse = v;
                if let Some(f) = self.faces.get_mut(fi) {
                    f.diffuse = order(v);
                }
            }
            if shading.specular {
                Self::corners(b, [56, 55, 119, 120], [0; 3], None, None)?;
            }
            for l in 0..shading.layers as usize {
                let third_set = self.attributes_at(third, Some(l))?;
                let split_set = split_tex.get(l).cloned().unwrap_or_default();
                let v = Self::corners(
                    b,
                    [39, 29, 121, 122],
                    self.prev_tex,
                    Some(&split_set),
                    Some(&third_set),
                )?;
                self.prev_tex = v;
                if let Some(c) = self.tex_faces.get_mut(l).and_then(|t| t.get_mut(fi)) {
                    *c = order(v);
                }
            }
        }

        // The new position, read first: what comes between takes no
        // bits, and a mesh cut short there keeps its faces as they were.
        let signs = b.cu8(20)?;
        let mags = [b.cu32(21)?, b.cu32(22)?, b.cu32(23)?];
        let predicted = if r > 0 {
            *self
                .positions
                .get(split as usize)
                .ok_or_else(|| malformed("a U3D split of a position yet to come"))?
        } else {
            [0.0; 3]
        };
        // The faces at each position.
        for f in move_faces.descending() {
            self.unjoin(split, f)?;
            self.adjoin(r, f)?;
        }
        for fi in first_new..self.faces.len() {
            let face = self.faces.get(fi).map(|f| f.positions).unwrap_or_default();
            for p in face {
                self.adjoin(p, fi as u32)?;
            }
        }
        let around = self.faces_at(r);
        let normal_positions = self.positions_of(&around)?;
        let p = differ(signs, mags, self.declaration.quant_position, predicted);
        self.positions.push(p);
        for u in updates {
            match u {
                Update::Position(f, k, v) => {
                    if let Some(c) = self.faces.get_mut(f).and_then(|f| f.positions.get_mut(k)) {
                        *c = v;
                    }
                }
                Update::Diffuse(f, k, v) => {
                    if let Some(c) = self.faces.get_mut(f).and_then(|f| f.diffuse.get_mut(k)) {
                        *c = v;
                    }
                }
                Update::Tex(l, f, k, v) => {
                    if let Some(c) = self
                        .tex_faces
                        .get_mut(l)
                        .and_then(|t| t.get_mut(f))
                        .and_then(|c| c.get_mut(k))
                    {
                        *c = v;
                    }
                }
            }
        }

        // The normals, read past.
        if !self.declaration.exclude_normals {
            for p in normal_positions.descending() {
                let faces = self.faces_at(p).0.len();
                let count = b.cu32(40)?;
                for _ in 0..count {
                    b.cu8(41)?;
                    for c in 42..45 {
                        b.cu32(c)?;
                    }
                }
                for _ in 0..faces {
                    b.cu32(45)?;
                }
            }
        }
        Ok(())
    }

    /// The faces at a position, for the normals of its corners.
    pub(super) fn around(&self, p: u32) -> &[u32] {
        self.adjacency
            .get(p as usize)
            .map_or(&[], |s| s.0.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_gives_its_members_from_the_greatest() {
        let mut work = 0;
        let mut s = Set::default();
        for v in [5, 1, 9, 5] {
            s.insert(v, &mut work);
        }
        assert_eq!(s.nth(0).unwrap(), 9);
        assert_eq!(s.nth(2).unwrap(), 1);
        assert!(s.nth(3).is_err());
        s.remove(9, &mut work);
        assert_eq!(s.nth(0).unwrap(), 5);
    }

    #[test]
    fn a_split_of_a_position_yet_to_come_takes_no_memory() {
        // A mesh that may hold many positions, whose second resolution
        // splits one far past the first, in plain values.
        let mut clod = Clod::new(Declaration {
            exclude_normals: true,
            faces: 10,
            positions: 12_000_000,
            shadings: vec![Shading::default()],
            ..Declaration::default()
        });
        fn u32s(data: &mut Vec<u8>, v: &[u32]) {
            data.extend(v.iter().flat_map(|v| v.to_le_bytes()));
        }
        let mut data = Vec::new();
        u32s(&mut data, &[0, 2]); // from resolution 0 to 2
        // Resolution 0: its split, no colors, no faces, its position.
        u32s(&mut data, &[0]);
        data.extend([0u8; 6]);
        u32s(&mut data, &[0]);
        data.push(0);
        u32s(&mut data, &[0, 0, 0]);
        // Resolution 1 splits position 12 000 000 with a face.
        u32s(&mut data, &[12_000_000]);
        data.extend([0u8; 6]);
        u32s(&mut data, &[1, 0]);
        data.extend([1, 2]);
        u32s(&mut data, &[0]);
        let mut b = Bits::new(&data, true, 1000);
        assert!(clod.progressive(&mut b).is_err());
        assert_eq!(clod.positions.len(), 1);
        assert!(clod.adjacency.len() <= 2);
    }

    #[test]
    fn b_090_the_normals_of_a_base_mesh_are_kept() {
        let declaration = || Declaration {
            faces: 1,
            positions: 3,
            shadings: vec![Shading::default()],
            ..Declaration::default()
        };
        let mut data = Vec::new();
        for v in [1u32, 3, 2, 0, 0, 0] {
            data.extend(v.to_le_bytes());
        }
        for v in [
            0f32, 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., -1.,
        ] {
            data.extend(v.to_le_bytes());
        }
        // The face, its corners each with a position and a normal.
        for v in [0u32, 0, 0, 1, 1, 2, 0] {
            data.extend(v.to_le_bytes());
        }
        let mut clod = Clod::new(declaration());
        clod.base(&mut Bits::new(&data, true, 1000)).unwrap();
        let (up, down) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]);
        assert_eq!(clod.file_normals, [[up, down, up]]);
        // A normal past those given leaves them all out.
        let last = data.len() - 4;
        data[last] = 7;
        let mut clod = Clod::new(declaration());
        clod.base(&mut Bits::new(&data, true, 1000)).unwrap();
        assert!(clod.file_normals.is_empty());
        assert_eq!(clod.faces.len(), 1);
    }

    #[test]
    fn a_difference_is_added_to_its_prediction_by_its_signs() {
        assert_eq!(differ(0b10, [2, 3], 0.5, [1.0, 1.0]), [2.0, -0.5]);
    }
}

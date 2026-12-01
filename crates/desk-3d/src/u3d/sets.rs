// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The sets of lines and of points of U3D (ECMA-363, clauses 9.6.2 and
//! 9.6.3), read as the decoder of reference reads them (B-094). A set is
//! declared with how many of each thing it may hold and the shadings of
//! its lines or points, then given as a progression: each step adds a
//! position, as a difference from the position it splits from, and the
//! lines that end there, or the points on it, with their colors.
//!
//! The colors of a line are predicted from those of the lines already at
//! the position it splits from, added and multiplied by their count, and
//! those of a point from the color of the point of that index, made of
//! length one, as the decoder of reference does; the normals and the
//! texture coordinates are read past, as lines and points are drawn with
//! no light and no texture.

use super::bits::Bits;
use crate::{Error, Result, limits, malformed};

const STATIC: u32 = 0x400;

// The contexts of the values, those of the meshes of U3D.
const COUNT: u32 = 1;
const SHADING: u32 = 1;
const POSITION_SIGNS: u32 = 20;
const POSITION: u32 = 21;
const TEX_SIGNS: u32 = 32;
const TEX: u32 = 33;
const TEX_DUP: u32 = 39;
const NORMAL_COUNT: u32 = 40;
const NORMAL_SIGNS: u32 = 41;
const NORMAL: u32 = 42;
const NORMAL_INDEX: u32 = 45;
const COLOR_DUP: u32 = 56;
const COLOR: u32 = 60;

/// How many steps of the work of predicting colors a file may take,
/// against one made to take forever.
const WORK: u64 = 1 << 31;

/// Whether a set holds lines or points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Lines,
    Points,
}

/// What the lines or points of a shading have.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shading {
    pub(super) diffuse: bool,
    specular: bool,
    layers: u32,
}

/// A set of lines or points, as far as it is read.
#[derive(Debug)]
pub(super) struct Set {
    pub(super) kind: Kind,
    max_positions: u32,
    max_items: u32,
    has_tex: bool,
    pub(super) shadings: Vec<Shading>,
    quant_position: f32,
    quant_diffuse: f32,
    pub(super) positions: Vec<[f32; 3]>,
    /// The colors, as blue, green, red and alpha, as the decoder of
    /// reference keeps them.
    pub(super) diffuse: Vec<[f32; 4]>,
    /// The lines, by their positions, their shading and their colors.
    pub(super) lines: Vec<Line>,
    /// The points, by their position, their shading and their color.
    pub(super) points: Vec<Point>,
    /// The lines at each position, as the progression made them before
    /// the step being read.
    around: Vec<Vec<u32>>,
    /// The work of predicting colors spent so far by the whole file,
    /// which its reader carries from one set to the next.
    pub(super) work: u64,
}

/// A line of a set.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Line {
    pub(super) positions: [u32; 2],
    pub(super) shading: u32,
    pub(super) diffuse: Option<[u32; 2]>,
}

/// A point of a set.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Point {
    pub(super) position: u32,
    pub(super) shading: u32,
    pub(super) diffuse: Option<u32>,
}

/// Reads the declaration of a set, after its name and the index in its
/// chain.
pub(super) fn declaration(b: &mut Bits<'_>, kind: Kind) -> Result<Set> {
    b.u32()?; // reserved
    let max_items = b.u32()?;
    let max_positions = b.u32()?;
    b.u32()?; // normals
    b.u32()?; // diffuse colors
    b.u32()?; // specular colors
    let tex = b.u32()?;
    let shadings = b.u32()?;
    if shadings > 1024
        || max_positions as usize > limits::CORNERS
        || max_items as usize > limits::TRIANGLES
    {
        return Err(Error::TooLarge);
    }
    let mut list = Vec::new();
    for _ in 0..shadings {
        let attributes = b.u32()?;
        let layers = b.u32()?;
        if layers > 8 {
            return Err(malformed("a U3D set with more than 8 texture layers"));
        }
        for _ in 0..layers {
            b.u32()?; // the dimensions of its coordinates
        }
        b.u32()?; // its shading before the shadings were packed
        list.push(Shading {
            diffuse: attributes & 1 != 0,
            specular: attributes & 2 != 0,
            layers,
        });
    }
    for _ in 0..3 {
        b.u32()?; // quality factors
    }
    let quant_position = b.f32()?;
    b.f32()?; // normals
    b.f32()?; // texture coordinates
    let quant_diffuse = b.f32()?;
    b.f32()?; // specular colors
    // Its parameters and its skeleton are not needed.
    Ok(Set {
        kind,
        max_positions,
        max_items,
        has_tex: tex != 0,
        shadings: list,
        quant_position,
        quant_diffuse,
        positions: Vec::new(),
        diffuse: Vec::new(),
        lines: Vec::new(),
        points: Vec::new(),
        around: Vec::new(),
        work: 0,
    })
}

/// Three or four magnitudes with their signs, each step worth `quant`.
fn signed<const N: usize>(signs: u32, magnitudes: [u32; N], quant: f32) -> [f32; N] {
    let mut out = [0f32; N];
    for (k, (o, m)) in out.iter_mut().zip(magnitudes).enumerate() {
        let v = quant * m as f32;
        *o = if signs & (1 << k) != 0 { -v } else { v };
    }
    out
}

impl Set {
    /// Reads a continuation: the steps from its start resolution to its
    /// end one.
    pub(super) fn continuation(&mut self, b: &mut Bits<'_>) -> Result<()> {
        b.u32()?; // its start resolution
        let end = b.u32()?;
        if end > self.max_positions {
            return Err(malformed("a U3D set with more positions than it declares"));
        }
        // The steps go on from where the set is to the end resolution,
        // as the decoder of reference counts them.
        while (self.positions.len() as u32) < end {
            let current = self.positions.len() as u32;
            self.step(b, current)?;
        }
        Ok(())
    }

    /// One step: a position, its normals, and its lines or points.
    fn step(&mut self, b: &mut Bits<'_>, current: u32) -> Result<()> {
        let split = b.cu32(STATIC + current.max(1))?;
        if current > 0 && split >= current {
            return Err(malformed(
                "a U3D set that splits a position it does not have",
            ));
        }
        let signs = b.cu8(POSITION_SIGNS)?;
        let d = [
            b.cu32(POSITION)?,
            b.cu32(POSITION + 1)?,
            b.cu32(POSITION + 2)?,
        ];
        let d = signed(signs, d, self.quant_position);
        let from = if current > 0 {
            self.positions
                .get(split as usize)
                .copied()
                .unwrap_or_default()
        } else {
            [0.0; 3]
        };
        self.positions
            .push([from[0] + d[0], from[1] + d[1], from[2] + d[2]]);
        self.around.push(Vec::new());
        let normals = b.cu32(NORMAL_COUNT)?;
        for _ in 0..normals {
            b.cu8(NORMAL_SIGNS)?;
            for k in 0..3 {
                b.cu32(NORMAL + k)?;
            }
            // Against a file that gives normals without end.
            self.work += 1;
            if self.work > WORK {
                return Err(Error::TooLarge);
            }
        }
        let count = b.cu32(COUNT)?;
        let first_new = self.lines.len();
        for _ in 0..count {
            let shading = b.cu32(SHADING)?;
            let Some(&s) = self.shadings.get(shading as usize) else {
                return Err(malformed("a U3D set with a shading it does not declare"));
            };
            match self.kind {
                Kind::Lines => {
                    let other = b.cu32(STATIC + current)?;
                    if other > current {
                        return Err(malformed("a U3D line to a position it does not have"));
                    }
                    let mut colors = [None; 2];
                    for c in &mut colors {
                        b.cu32(NORMAL_INDEX)?;
                        *c = self.color(b, s, current, split)?;
                    }
                    let diffuse = match colors {
                        [Some(a), Some(b)] => Some([a, b]),
                        _ => None,
                    };
                    self.lines.push(Line {
                        positions: [other, current],
                        shading,
                        diffuse,
                    });
                    if self.lines.len() > self.max_items as usize {
                        return Err(malformed("a U3D set with more lines than it declares"));
                    }
                }
                Kind::Points => {
                    b.cu32(NORMAL_INDEX)?;
                    let diffuse = self.color(b, s, current, split)?;
                    self.points.push(Point {
                        position: current,
                        shading,
                        diffuse,
                    });
                    if self.points.len() > self.max_items as usize {
                        return Err(malformed("a U3D set with more points than it declares"));
                    }
                }
            }
        }
        // The lines of this step are found at their positions from the
        // next one.
        for (i, line) in self.lines.iter().enumerate().skip(first_new) {
            for p in line.positions {
                if let Some(list) = self.around.get_mut(p as usize) {
                    list.push(i as u32);
                }
            }
        }
        Ok(())
    }

    /// Reads the colors and texture coordinates of an end of a line or of
    /// a point, and gives the index of its diffuse color.
    fn color(
        &mut self,
        b: &mut Bits<'_>,
        shading: Shading,
        current: u32,
        split: u32,
    ) -> Result<Option<u32>> {
        let mut diffuse = None;
        if shading.diffuse {
            if b.cu8(COLOR_DUP)? == 0 {
                let signs = b.cu8(NORMAL_SIGNS)?;
                let m = [
                    b.cu32(COLOR)?,
                    b.cu32(COLOR + 1)?,
                    b.cu32(COLOR + 2)?,
                    b.cu32(COLOR + 3)?,
                ];
                let d = signed(signs, m, self.quant_diffuse);
                let p = self.predicted(current, split)?;
                self.diffuse
                    .push([p[0] + d[0], p[1] + d[1], p[2] + d[2], p[3] + d[3]]);
                if self.diffuse.len() > limits::CORNERS {
                    return Err(Error::TooLarge);
                }
            }
            diffuse = self.diffuse.len().checked_sub(1).map(|i| i as u32);
        }
        if shading.specular && b.cu8(COLOR_DUP)? == 0 {
            b.cu8(NORMAL_SIGNS)?;
            for k in 0..4 {
                b.cu32(COLOR + k)?;
            }
        }
        if self.has_tex {
            for _ in 0..shading.layers {
                if b.cu8(TEX_DUP)? == 0 {
                    b.cu8(TEX_SIGNS)?;
                    for k in 0..4 {
                        b.cu32(TEX + k)?;
                    }
                }
            }
        }
        Ok(diffuse)
    }

    /// The color a new one is predicted to be, as the decoder of
    /// reference predicts it.
    fn predicted(&mut self, current: u32, split: u32) -> Result<[f32; 4]> {
        if current == 0 || self.diffuse.is_empty() {
            return Ok([0.0; 4]);
        }
        match self.kind {
            Kind::Lines => {
                let Some(at) = self.around.get(split as usize) else {
                    return Ok([0.0; 4]);
                };
                self.work += at.len() as u64 + 1;
                if self.work > WORK {
                    return Err(Error::TooLarge);
                }
                let mut sum = [0f32; 4];
                for &i in at {
                    let Some(line) = self.lines.get(i as usize) else {
                        continue;
                    };
                    // A line of a shading with no colors takes the first.
                    let ends = line.diffuse.unwrap_or_default();
                    let end = if line.positions[0] == split {
                        ends[0]
                    } else {
                        ends[1]
                    };
                    let c = self.diffuse.get(end as usize).copied().unwrap_or_default();
                    for (s, v) in sum.iter_mut().zip(c) {
                        *s += v;
                    }
                }
                // The decoder of reference scales the sum by the count
                // of lines, not down by it; the encoder does the same, so
                // the colors of a file come out as they went in.
                Ok(sum.map(|v| v * at.len() as f32))
            }
            Kind::Points => {
                if self.points.is_empty() {
                    return Ok([0.0; 4]);
                }
                // The point of the index of the position split from; one
                // not read yet has the first color.
                if split >= self.max_items {
                    return Ok([0.0; 4]);
                }
                let point = self.points.get(split as usize).copied().unwrap_or_default();
                let c = self
                    .diffuse
                    .get(point.diffuse.unwrap_or_default() as usize)
                    .copied()
                    .unwrap_or_default();
                let length = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
                Ok(if length > 0.0 && length.is_finite() {
                    [c[0] / length, c[1] / length, c[2] / length, c[3]]
                } else {
                    [0.0, 0.0, 0.0, c[3]]
                })
            }
        }
    }
}

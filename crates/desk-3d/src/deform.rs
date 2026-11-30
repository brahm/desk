// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Meshes whose corners move each on its own (B-082): by the shapes a
//! mesh moves between, the blend shapes of FBX and the morph targets of
//! glTF, and by the joints of its skin, which bend it as they turn.
//!
//! The corners of such a mesh are kept as the file gives them, before
//! its shapes and its skin. At a time, the weights of its shapes add how
//! far each corner goes in each shape, and then each corner goes where
//! the joints of the skin it hangs from take it, in the measure of its
//! weights. The [`Mesh`](crate::Mesh) of the scene holds the corners at
//! rest, so that a scene drawn without its animation draws them there.

use crate::animation::Interpolation;
use crate::matrix::{Matrix, invert, mul, normal, point};

/// The most shapes of a mesh.
pub(crate) const SHAPES: usize = 256;

/// The most corners of the shapes of a scene, in all, as a file may give
/// many shapes of few control points to a mesh of many corners; with
/// what reading them takes.
pub(crate) const SHAPE_NUMBERS: usize = 4 * 1024 * 1024;

/// The most joints of the skins of the meshes of a scene, in all, each
/// mesh counting the joints of its skin: they are placed again for each
/// time a scene is drawn.
pub(crate) const SKIN_JOINTS: usize = 65_536;

/// The corners of a mesh and their normals, as a pose places them.
pub(crate) type Posed = (Vec<[f32; 3]>, Vec<[f32; 3]>);

/// A mesh whose corners move each on its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Deform {
    /// The corners before the shapes and the skin: in the space the skin
    /// takes them from, or where the mesh is kept when it has no skin.
    pub(crate) positions: Vec<[f32; 3]>,
    /// Their normals, or none.
    pub(crate) normals: Vec<[f32; 3]>,
    /// The shapes the mesh moves between.
    pub(crate) shapes: Vec<Shape>,
    /// The weight of each shape at rest.
    pub(crate) weights: Vec<f32>,
    /// The weights over time, if they change.
    pub(crate) track: Option<Weights>,
    /// The skin, if joints bend the mesh.
    pub(crate) skin: Option<Skin>,
}

/// A shape: how far each corner goes, and how its normal turns, at a
/// weight of 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shape {
    pub(crate) positions: Vec<[f32; 3]>,
    /// None when the shape does not turn the normals.
    pub(crate) normals: Vec<[f32; 3]>,
}

/// The joints that bend a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Skin {
    /// Each joint of the skin, by its index among the joints of the
    /// animation, with what takes the corners into its space at rest:
    /// the inverse of where it was when the skin was bound.
    pub(crate) joints: Vec<(usize, Matrix)>,
    /// For each corner, up to four joints of the skin and their weights.
    pub(crate) influences: Vec<[(u16, f32); 4]>,
}

impl Skin {
    /// Leaves out the weights of joints past those of the skin, and
    /// makes those of each corner add up to 1, as glTF has them; a
    /// corner with no weight keeps none.
    pub(crate) fn clean(&mut self) {
        let joints = self.joints.len();
        for corner in &mut self.influences {
            for (j, w) in corner.iter_mut() {
                if usize::from(*j) >= joints || !(*w > 0.0 && w.is_finite()) {
                    *j = 0;
                    *w = 0.0;
                }
            }
            let total: f32 = corner.iter().map(|(_, w)| w).sum();
            if total > 0.0 && total.is_finite() {
                for (_, w) in corner.iter_mut() {
                    *w /= total;
                }
            }
        }
    }
}

/// The weights of the shapes of a mesh over time.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Weights {
    pub(crate) interpolation: Interpolation,
    /// The times of the keys, in seconds, each after the one before.
    pub(crate) times: Vec<f32>,
    /// The weights at those keys, one for each shape; three times as many
    /// for a cubic spline: the tangents in, the weights and the tangents
    /// out.
    pub(crate) values: Vec<f32>,
}

impl Weights {
    /// The weights of `n` shapes at a time, held at the first and the
    /// last keys.
    fn at(&self, n: usize, time: f32) -> Option<Vec<f32>> {
        let cubic = self.interpolation == Interpolation::Cubic;
        let stride = if cubic { 3 * n } else { n };
        let value = |k: usize, part: usize| -> Option<&[f32]> {
            let from = k.checked_mul(stride)? + part * n;
            self.values.get(from..from + n)
        };
        let middle = usize::from(cubic);
        let last = self.times.len().checked_sub(1)?;
        let next = self.times.partition_point(|t| *t <= time);
        if next == 0 {
            return value(0, middle).map(<[f32]>::to_vec);
        }
        if next > last {
            return value(last, middle).map(<[f32]>::to_vec);
        }
        let k = next - 1;
        let (t0, t1) = (*self.times.get(k)?, *self.times.get(next)?);
        let span = t1 - t0;
        let s = if span > 0.0 { (time - t0) / span } else { 0.0 };
        let (a, b) = (value(k, middle)?, value(next, middle)?);
        Some(match self.interpolation {
            Interpolation::Step => a.to_vec(),
            Interpolation::Linear => a.iter().zip(b).map(|(a, b)| a + (b - a) * s).collect(),
            Interpolation::Cubic => {
                let (out_a, in_b) = (value(k, 2)?, value(next, 0)?);
                let (s2, s3) = (s * s, s * s * s);
                (0..n)
                    .map(|i| {
                        let get = |v: &[f32]| v.get(i).copied().unwrap_or(0.0);
                        (2.0 * s3 - 3.0 * s2 + 1.0) * get(a)
                            + (s3 - 2.0 * s2 + s) * get(out_a) * span
                            + (-2.0 * s3 + 3.0 * s2) * get(b)
                            + (s3 - s2) * get(in_b) * span
                    })
                    .collect()
            }
        })
    }

    /// The time of the last key.
    pub(crate) fn end(&self) -> f32 {
        self.times.last().copied().unwrap_or(0.0)
    }
}

impl Deform {
    /// The weights of the shapes at a time, or at rest.
    pub(crate) fn weights_at(&self, time: Option<f32>) -> Vec<f32> {
        let n = self.shapes.len();
        let mut w = time
            .and_then(|t| self.track.as_ref()?.at(n, t))
            .unwrap_or_else(|| self.weights.clone());
        w.resize(n, 0.0);
        w
    }

    /// The corners and normals at a time, or at rest, with the joints of
    /// the animation where `worlds` has them: in the space of the scene
    /// for a mesh with a skin, and where the mesh is kept for one
    /// without. The normals are none when the mesh has none.
    pub(crate) fn pose(&self, worlds: &[Matrix], time: Option<f32>) -> Posed {
        self.pose_every(worlds, time, 1, true)
    }

    /// The pose of every `step`th corner, with or without the normals.
    pub(crate) fn pose_every(
        &self,
        worlds: &[Matrix],
        time: Option<f32>,
        step: usize,
        with_normals: bool,
    ) -> Posed {
        let weights = self.weights_at(time);
        let shapes: Vec<(&Shape, f32)> = self
            .shapes
            .iter()
            .zip(weights)
            .filter(|(_, w)| *w != 0.0 && w.is_finite())
            .collect();
        let with_normals = with_normals && step == 1 && self.normals.len() == self.positions.len();
        // What takes the corners into each joint, and on to where it is.
        let joints: Vec<(Matrix, Option<Matrix>)> = self
            .skin
            .iter()
            .flat_map(|s| &s.joints)
            .map(|(j, bind)| {
                let m = worlds.get(*j).map_or(*bind, |w| mul(bind, w));
                (m, with_normals.then(|| invert(&m)).flatten())
            })
            .collect();
        let mut positions = Vec::with_capacity(self.positions.len() / step.max(1) + 1);
        let mut normals = Vec::new();
        for (i, p) in self.positions.iter().enumerate().step_by(step.max(1)) {
            let mut p = *p;
            let mut n = if with_normals {
                self.normals.get(i).copied()
            } else {
                None
            };
            for (shape, w) in &shapes {
                if let Some(d) = shape.positions.get(i) {
                    p = crate::zip_with(p, *d, |p, d| p + d * w);
                }
                if let (Some(n), Some(d)) = (n.as_mut(), shape.normals.get(i)) {
                    *n = crate::zip_with(*n, *d, |n, d| n + d * w);
                }
            }
            if let Some(influences) = self.skin.as_ref().and_then(|s| s.influences.get(i)) {
                let mut sum = [0f32; 3];
                let mut turned = [0f32; 3];
                let mut total = 0.0;
                for &(k, w) in influences {
                    let Some((m, inverse)) = joints.get(usize::from(k)) else {
                        continue;
                    };
                    if !(w > 0.0 && w.is_finite()) {
                        continue;
                    }
                    let q = point(m, p);
                    sum = crate::zip_with(sum, q, |s, q| s + q * w);
                    if let (Some(n), Some(inverse)) = (n, inverse) {
                        let t = normal(inverse, n);
                        turned = crate::zip_with(turned, t, |s, t| s + t * w);
                    }
                    total += w;
                }
                if total > 0.0 {
                    p = sum.map(|s| s / total);
                    if n.is_some() {
                        n = Some(turned);
                    }
                }
            }
            positions.push(p);
            if let Some(n) = n {
                normals.push(unit(n));
            }
        }
        if normals.len() != positions.len() {
            normals.clear();
        }
        (positions, normals)
    }
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 0.0 && n.is_finite() {
        v.map(|c| c / n)
    } else {
        [0.0; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{IDENTITY, translate};

    #[test]
    fn b_082_shapes_and_skins_move_each_corner() {
        let deform = Deform {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 2],
            shapes: vec![Shape {
                positions: vec![[0.0, 2.0, 0.0], [0.0, 0.0, 0.0]],
                normals: Vec::new(),
            }],
            weights: vec![0.5],
            track: Some(Weights {
                interpolation: Interpolation::Linear,
                times: vec![0.0, 2.0],
                values: vec![0.0, 1.0],
            }),
            skin: Some(Skin {
                // The first joint where it was bound; the second bound
                // at 1 along X and now at 4.
                joints: vec![(0, IDENTITY), (1, translate(&[-1.0, 0.0, 0.0]))],
                influences: vec![
                    [(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)],
                    [(0, 1.0), (1, 1.0), (0, 0.0), (0, 0.0)],
                ],
            }),
        };
        let worlds = [IDENTITY, translate(&[4.0, 0.0, 0.0])];
        let (p, n) = deform.pose(&worlds, None);
        // At rest, half the shape.
        assert_eq!(p[0], [0.0, 1.0, 0.0]);
        // Half by a joint that has not moved, half by one moved 3.
        assert_eq!(p[1], [2.5, 0.0, 0.0]);
        assert_eq!(n, [[0.0, 0.0, 1.0]; 2]);
        let (p, _) = deform.pose(&worlds, Some(1.0));
        assert_eq!(p[0], [0.0, 1.0, 0.0]);
        let (p, _) = deform.pose(&worlds, Some(5.0));
        assert_eq!(p[0], [0.0, 2.0, 0.0]);
        let (p, n) = deform.pose_every(&worlds, None, 2, true);
        assert_eq!((p.len(), n.len()), (1, 0));
    }

    #[test]
    fn b_082_the_weights_of_a_skin_are_cleaned() {
        let mut skin = Skin {
            joints: vec![(0, IDENTITY), (1, IDENTITY)],
            influences: vec![[(0, 0.3), (1, 0.1), (7, 0.5), (0, f32::NAN)], [(0, 0.0); 4]],
        };
        skin.clean();
        // A joint past the skin's is left out, and the rest make 1.
        let [a, b, c, d] = skin.influences[0];
        assert!((a.1 - 0.75).abs() < 1e-6 && (b.1 - 0.25).abs() < 1e-6);
        assert_eq!((c, d), ((0, 0.0), (0, 0.0)));
        assert_eq!(skin.influences[1], [(0, 0.0); 4]);
    }

    #[test]
    fn b_082_cubic_weights_end_at_their_keys() {
        let w = Weights {
            interpolation: Interpolation::Cubic,
            times: vec![0.0, 1.0],
            values: vec![0.0, 1.0, 0.0, 0.0, 3.0, 0.0],
        };
        assert_eq!(w.at(1, 0.0), Some(vec![1.0]));
        assert_eq!(w.at(1, 1.0), Some(vec![3.0]));
        assert_eq!(w.at(1, 0.5), Some(vec![2.0]));
        assert_eq!(w.end(), 1.0);
    }
}

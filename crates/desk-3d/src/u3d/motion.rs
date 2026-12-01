// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The motions of U3D (ECMA-363, clause 9.8.1) and the animation
//! modifier that plays one on a node (clause 9.5.1), read as the decoder
//! of reference reads them (B-094).
//!
//! A motion is a list of tracks, each of keys of a time, a displacement,
//! a rotation and a scale, each given as it differs from the key before:
//! the first and the last as plain numbers, the others quantized. A node
//! whose animation modifier plays a single track is moved by the first
//! track of its first motion, in its own space: the decoder of reference
//! multiplies the transform of the node by that of the key. The motions
//! of bones, which bend a mesh by its skeleton, are left.

use super::bits::Bits;
use crate::{Error, Result, limits};

const SIGN_TIME: u32 = 1;
const TIME: u32 = 2;
const SIGN_DISPLACEMENT: u32 = 3;
const DISPLACEMENT: u32 = 4;
const SIGN_ROTATION: u32 = 5;
const ROTATION: u32 = 6;
const SIGN_SCALE: u32 = 7;
const SCALE: u32 = 8;

/// The attribute of an animation modifier that plays a single track on
/// its node, not bones.
const SINGLE_TRACK: u32 = 0x4;

/// The attribute of an animation modifier that plays: one without it
/// leaves its node at rest.
const PLAYING: u32 = 0x1;

/// A key of a track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Key {
    pub(super) time: f32,
    pub(super) displacement: [f32; 3],
    /// As w, x, y and z.
    pub(super) rotation: [f32; 4],
    pub(super) scale: [f32; 3],
}

impl Default for Key {
    fn default() -> Self {
        Self {
            time: 0.0,
            displacement: [0.0; 3],
            rotation: [1.0, 0.0, 0.0, 0.0],
            scale: [1.0; 3],
        }
    }
}

/// The product of two quaternions of w, x, y and z: `a`, then `b` in its
/// frame.
fn product(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [aw, ax, ay, az] = a;
    let [bw, bx, by, bz] = b;
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// Three magnitudes with their signs, each step worth `quant`.
fn signed(signs: u32, m: [u32; 3], quant: f32) -> [f32; 3] {
    let mut out = [0.0; 3];
    for (k, (o, m)) in out.iter_mut().zip(m).enumerate() {
        let v = quant * m as f32;
        *o = if signs & (1 << k) != 0 { -v } else { v };
    }
    out
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Reads a motion, after its name: its tracks by their names, each the
/// list of its keys. `keys` counts the keys read so far, against
/// [`limits::ANIMATION_KEYS`].
pub(super) fn read(b: &mut Bits<'_>, keys: &mut usize) -> Result<Vec<(String, Vec<Key>)>> {
    let count = b.u32()?;
    let quant_time = b.f32()?;
    let quant_rotation = b.f32()?;
    let mut tracks = Vec::new();
    for _ in 0..count {
        let name = b.string()?;
        let times = b.u32()?;
        *keys = keys.saturating_add(times as usize);
        if *keys > limits::ANIMATION_KEYS {
            return Err(Error::TooLarge);
        }
        let quant_displacement = b.f32()?;
        let quant_scale = b.f32()?;
        let mut list: Vec<Key> = Vec::with_capacity(times as usize);
        let mut before = Key::default();
        for j in 0..times {
            // The first and the last keys are plain numbers.
            let plain = j == 0 || j + 1 == times;
            let d_time = if plain {
                b.f32()?
            } else {
                let sign = b.cu8(SIGN_TIME)?;
                let v = quant_time * b.cu32(TIME)? as f32;
                if sign & 1 != 0 { -v } else { v }
            };
            let d_displacement = if plain {
                [b.f32()?, b.f32()?, b.f32()?]
            } else {
                let signs = b.cu8(SIGN_DISPLACEMENT)?;
                let m = [
                    b.cu32(DISPLACEMENT)?,
                    b.cu32(DISPLACEMENT)?,
                    b.cu32(DISPLACEMENT)?,
                ];
                signed(signs, m, quant_displacement)
            };
            let rotation = if plain {
                [b.f32()?, b.f32()?, b.f32()?, b.f32()?]
            } else {
                let signs = b.cu8(SIGN_ROTATION)?;
                let [x, y, z] = [b.cu32(ROTATION)?, b.cu32(ROTATION)?, b.cu32(ROTATION)?]
                    .map(|v| (quant_rotation * v as f32).min(1.0));
                let w = (1.0
                    - f64::from(x) * f64::from(x)
                    - f64::from(y) * f64::from(y)
                    - f64::from(z) * f64::from(z))
                .abs()
                .sqrt() as f32;
                let mut q = [w, x, y, z];
                for (k, v) in q.iter_mut().enumerate() {
                    if signs & (1 << k) != 0 {
                        *v = -*v;
                    }
                }
                product(before.rotation, q)
            };
            let d_scale = if plain {
                [b.f32()?, b.f32()?, b.f32()?]
            } else {
                let signs = b.cu8(SIGN_SCALE)?;
                let m = [b.cu32(SCALE)?, b.cu32(SCALE)?, b.cu32(SCALE)?];
                signed(signs, m, quant_scale)
            };
            let key = Key {
                time: before.time + d_time,
                displacement: add(before.displacement, d_displacement),
                rotation,
                scale: add(before.scale, d_scale),
            };
            list.push(key);
            before = key;
        }
        tracks.push((name, list));
    }
    Ok(tracks)
}

/// What an animation modifier plays on its node: the name of its first
/// motion and how fast, none for one of bones, one that does not play or
/// one with no motion.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Play {
    pub(super) motion: String,
    pub(super) speed: f32,
}

/// Reads an animation modifier, after its name and the index in its
/// chain.
pub(super) fn modifier(b: &mut Bits<'_>) -> Result<Option<Play>> {
    let attributes = b.u32()?;
    let scale = b.f32()?;
    let count = b.u32()?;
    let mut first = None;
    for _ in 0..count {
        let name = b.string()?;
        b.u32()?; // whether it loops and keeps in step with the others
        b.f32()?; // its time offset, which the decoder of reference leaves
        let own = b.f32()?;
        if first.is_none() {
            first = Some((name, own));
        }
    }
    if attributes & SINGLE_TRACK == 0 || attributes & PLAYING == 0 {
        return Ok(None);
    }
    let Some((motion, own)) = first else {
        return Ok(None);
    };
    // One that does not move on in time rests.
    let speed = scale * own;
    Ok((speed.is_finite() && speed > 0.0).then_some(Play { motion, speed }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An animation modifier of a motion "M", after its name and index.
    fn modifier_of(attributes: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(attributes.to_le_bytes());
        out.extend(1f32.to_le_bytes()); // its time scale
        out.extend(1u32.to_le_bytes()); // one motion
        out.extend(1u16.to_le_bytes());
        out.push(b'M');
        out.extend(0u32.to_le_bytes());
        out.extend(0f32.to_le_bytes());
        out.extend(2f32.to_le_bytes()); // its own speed
        out
    }

    #[test]
    fn b_094_a_modifier_plays_only_when_it_says_it_does() {
        let play = |attributes| {
            let data = modifier_of(attributes);
            modifier(&mut Bits::new(&data, true, 0)).unwrap()
        };
        assert_eq!(
            play(SINGLE_TRACK | PLAYING),
            Some(Play {
                motion: "M".into(),
                speed: 2.0
            })
        );
        assert_eq!(play(SINGLE_TRACK), None);
        assert_eq!(play(PLAYING), None);
    }
}

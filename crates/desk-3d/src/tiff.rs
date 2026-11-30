// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! TIFF pictures, as the textures of U3D files may be (B-090): the first
//! picture of the file, of 8 bits a sample, gray, RGB or a palette, with
//! or without alpha, in strips or tiles, uncompressed or compressed by
//! PackBits, LZW or Deflate, with or without the horizontal predictor.
//! Other TIFF pictures (other depths, CMYK, YCbCr, JPEG inside) give
//! none.

use std::io::Read;

use crate::Texture;
use crate::texture::fits;

/// The most entries of the directory of a picture that are read.
const ENTRIES: usize = 512;
/// The most samples of a pixel.
const SAMPLES: usize = 8;

/// The bytes of the file, read in its byte order.
struct Reader<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl Reader<'_> {
    fn at<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.bytes.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let b = self.at::<2>(at)?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let b = self.at::<4>(at)?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    /// The values of an entry of the directory at `at`, of bytes, shorts
    /// or longs; none for other kinds or values beyond the file.
    fn values(&self, at: usize) -> Option<Vec<u32>> {
        let kind = self.u16(at.checked_add(2)?)?;
        let count = usize::try_from(self.u32(at.checked_add(4)?)?).ok()?;
        let size = match kind {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 => 4,
            _ => return None,
        };
        let total = count.checked_mul(size)?;
        let start = if total <= 4 {
            at.checked_add(8)?
        } else {
            usize::try_from(self.u32(at.checked_add(8)?)?).ok()?
        };
        // The values are in the file before they are allocated.
        self.bytes.get(start..start.checked_add(total)?)?;
        (0..count)
            .map(|i| {
                let at = start + i * size;
                match size {
                    1 => self.bytes.get(at).map(|&b| u32::from(b)),
                    2 => self.u16(at).map(u32::from),
                    _ => self.u32(at),
                }
            })
            .collect()
    }
}

/// The entries of the directory of a picture that are read.
#[derive(Default)]
struct Tags {
    width: Option<u32>,
    height: Option<u32>,
    bits: Vec<u32>,
    compression: Option<u32>,
    photometric: Option<u32>,
    strip_offsets: Vec<u32>,
    samples: Option<u32>,
    rows_per_strip: Option<u32>,
    strip_counts: Vec<u32>,
    planar: Option<u32>,
    predictor: Option<u32>,
    color_map: Vec<u32>,
    tile_width: Option<u32>,
    tile_height: Option<u32>,
    tile_offsets: Vec<u32>,
    tile_counts: Vec<u32>,
    extra: Option<u32>,
}

/// Decodes the first picture of a TIFF file; none when it is not one
/// that is read, is broken, or has more pixels than
/// [`crate::limits::TEXTURE_PIXELS`].
pub(crate) fn decode(bytes: &[u8]) -> Option<Texture> {
    let little = match bytes.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let r = Reader { bytes, little };
    let directory = usize::try_from(r.u32(4)?).ok()?;
    let entries = usize::from(r.u16(directory)?);
    let mut tags = Tags::default();
    for i in 0..entries.min(ENTRIES) {
        let at = directory.checked_add(2 + i * 12)?;
        let tag = r.u16(at)?;
        // Only the entries read are decoded.
        if !matches!(tag, 256..=259 | 262 | 273 | 277..=279 | 284 | 317 | 320 | 322..=325 | 338) {
            continue;
        }
        let Some(values) = r.values(at) else {
            continue;
        };
        let first = values.first().copied();
        match tag {
            256 => tags.width = first,
            257 => tags.height = first,
            258 => tags.bits = values,
            259 => tags.compression = first,
            262 => tags.photometric = first,
            273 => tags.strip_offsets = values,
            277 => tags.samples = first,
            278 => tags.rows_per_strip = first,
            279 => tags.strip_counts = values,
            284 => tags.planar = first,
            317 => tags.predictor = first,
            320 => tags.color_map = values,
            322 => tags.tile_width = first,
            323 => tags.tile_height = first,
            324 => tags.tile_offsets = values,
            325 => tags.tile_counts = values,
            338 => tags.extra = first,
            _ => {}
        }
    }
    picture(bytes, &tags)
}

fn picture(bytes: &[u8], tags: &Tags) -> Option<Texture> {
    let (width, height) = (tags.width?, tags.height?);
    if !fits(u64::from(width), u64::from(height)) {
        return None;
    }
    let samples = usize::try_from(tags.samples.unwrap_or(1)).ok()?;
    if !(1..=SAMPLES).contains(&samples)
        || tags.bits.is_empty()
        || tags.bits.iter().any(|&b| b != 8)
        || tags.planar.unwrap_or(1) != 1
    {
        return None;
    }
    let predictor = tags.predictor.unwrap_or(1);
    if !matches!(predictor, 1 | 2) {
        return None;
    }
    let compression = tags.compression.unwrap_or(1);
    let (w, h) = (width as usize, height as usize);
    // Strips are tiles as wide as the picture.
    let (tw, th, offsets, counts) = match (tags.tile_width, tags.tile_height) {
        (Some(tw), Some(th)) => {
            if tw == 0 || th == 0 || tw % 16 != 0 || th % 16 != 0 {
                return None;
            }
            // No larger than the picture, as the tiles of TIFF are
            // multiples of 16 that cover it.
            if tw as usize > w.next_multiple_of(16) || th as usize > h.next_multiple_of(16) {
                return None;
            }
            (
                tw as usize,
                th as usize,
                &tags.tile_offsets,
                &tags.tile_counts,
            )
        }
        _ => {
            let rows = tags.rows_per_strip.unwrap_or(height).clamp(1, height);
            (w, rows as usize, &tags.strip_offsets, &tags.strip_counts)
        }
    };
    let (across, down) = (w.div_ceil(tw), h.div_ceil(th));
    let tiles = across.checked_mul(down)?;
    let row = tw.checked_mul(samples)?;
    let size = row.checked_mul(th)?;
    // Uncompressed strips without their sizes, as some writers leave
    // them, are as long as they hold, or as the file.
    let whole: Vec<u32>;
    let counts = if counts.is_empty() && compression == 1 {
        whole = offsets
            .iter()
            .map(|&o| {
                let left = bytes.len().saturating_sub(o as usize);
                u32::try_from(size.min(left)).unwrap_or(u32::MAX)
            })
            .collect();
        &whole
    } else {
        counts
    };
    if offsets.len() < tiles || counts.len() < tiles {
        return None;
    }
    let mut pixels = vec![0u8; w * h * samples];
    for (i, (&offset, &count)) in offsets.iter().zip(counts).take(tiles).enumerate() {
        let start = usize::try_from(offset).ok()?;
        let end = start.checked_add(usize::try_from(count).ok()?)?;
        let data = bytes.get(start..end)?;
        let mut tile = inflate(compression, data, size)?;
        tile.resize(size, 0);
        if predictor == 2 {
            for line in tile.chunks_exact_mut(row) {
                for x in samples..row {
                    let left = *line.get(x - samples)?;
                    let here = line.get_mut(x)?;
                    *here = here.wrapping_add(left);
                }
            }
        }
        let (x0, y0) = ((i % across) * tw, (i / across) * th);
        let span = tw.min(w - x0) * samples;
        for y in 0..th.min(h - y0) {
            let from = tile.get(y * row..y * row + span)?;
            let at = ((y0 + y) * w + x0) * samples;
            pixels.get_mut(at..at + span)?.copy_from_slice(from);
        }
    }
    let rgba = colors(tags, &pixels, samples)?;
    Some(Texture {
        width,
        height,
        rgba,
    })
}

/// The pixels as RGBA, from their samples.
fn colors(tags: &Tags, pixels: &[u8], samples: usize) -> Option<Vec<u8>> {
    let photometric = tags.photometric?;
    let color = match photometric {
        0 | 1 | 3 => 1,
        2 => 3,
        _ => return None,
    };
    if samples < color {
        return None;
    }
    // The sample after the colors is alpha unless the file says it is
    // other data.
    let alpha = samples > color && tags.extra.is_none_or(|e| matches!(e, 1 | 2));
    // Alpha that the colors were multiplied by.
    let associated = alpha && tags.extra == Some(1);
    let map = &tags.color_map;
    if photometric == 3 && map.len() < 3 * 256 {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels.len() / samples * 4);
    for p in pixels.chunks_exact(samples) {
        let s = |i: usize| p.get(i).copied().unwrap_or(0);
        let [r, g, b] = match photometric {
            0 => [255 - s(0); 3],
            1 => [s(0); 3],
            2 => [s(0), s(1), s(2)],
            _ => {
                let at = usize::from(s(0));
                let c = |k: usize| map.get(k * 256 + at).map_or(0, |v| (v >> 8) as u8);
                [c(0), c(1), c(2)]
            }
        };
        let a = if alpha { s(color) } else { 255 };
        let [r, g, b] = if associated && a > 0 {
            [r, g, b].map(|c| (u32::from(c) * 255 / u32::from(a)).min(255) as u8)
        } else {
            [r, g, b]
        };
        rgba.extend([r, g, b, a]);
    }
    Some(rgba)
}

/// The bytes of a strip or tile, at most `size` of them.
fn inflate(compression: u32, data: &[u8], size: usize) -> Option<Vec<u8>> {
    match compression {
        1 => Some(data.get(..size.min(data.len()))?.to_vec()),
        5 => Some(lzw(data, size)),
        8 | 32946 => {
            let mut out = Vec::new();
            let decoder = flate2::read::ZlibDecoder::new(data);
            // What was read before an error is kept, as other readers do.
            let _ = decoder.take(size as u64).read_to_end(&mut out);
            Some(out)
        }
        32773 => Some(pack_bits(data, size)),
        _ => None,
    }
}

fn pack_bits(data: &[u8], size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size);
    let mut at = 0;
    while out.len() < size {
        let Some(&n) = data.get(at) else {
            break;
        };
        at += 1;
        let n = n as i8;
        if n >= 0 {
            let run = usize::from(n.unsigned_abs()) + 1;
            let Some(literal) = data.get(at..(at + run).min(data.len())) else {
                break;
            };
            out.extend_from_slice(literal);
            at += run;
        } else if n != -128 {
            let Some(&v) = data.get(at) else {
                break;
            };
            at += 1;
            let run = usize::from(n.unsigned_abs()) + 1;
            out.extend(std::iter::repeat_n(v, run));
        }
    }
    out.truncate(size);
    out
}

/// The strings of the codes of LZW, each as the code of the string
/// before its last byte, that byte, its first byte and its length.
struct Table {
    prefix: Vec<u16>,
    suffix: Vec<u8>,
    first: Vec<u8>,
    length: Vec<u16>,
    next: usize,
}

impl Table {
    const CODES: usize = 4096;

    fn new() -> Self {
        let mut table = Table {
            prefix: vec![0; Self::CODES],
            suffix: vec![0; Self::CODES],
            first: vec![0; Self::CODES],
            length: vec![0; Self::CODES],
            next: 258,
        };
        for (i, ((s, f), l)) in table
            .suffix
            .iter_mut()
            .zip(&mut table.first)
            .zip(&mut table.length)
            .take(256)
            .enumerate()
        {
            (*s, *f, *l) = (i as u8, i as u8, 1);
        }
        table
    }

    fn first(&self, code: usize) -> u8 {
        self.first.get(code).copied().unwrap_or(0)
    }

    /// Adds the string of `from` and `byte`, while there is room.
    fn add(&mut self, from: usize, byte: u8) {
        let (first, length) = (
            self.first(from),
            self.length.get(from).copied().unwrap_or(0),
        );
        let at = self.next;
        if let (Some(p), Some(s), Some(f), Some(l)) = (
            self.prefix.get_mut(at),
            self.suffix.get_mut(at),
            self.first.get_mut(at),
            self.length.get_mut(at),
        ) {
            (*p, *s, *f, *l) = (from as u16, byte, first, length.saturating_add(1));
            self.next += 1;
        }
    }

    /// Writes the string of a code at the end of `out`.
    fn write(&self, code: usize, out: &mut Vec<u8>) {
        let len = usize::from(self.length.get(code).copied().unwrap_or(0));
        let start = out.len();
        out.resize(start + len, 0);
        let mut c = code;
        for o in out.iter_mut().skip(start).rev() {
            *o = self.suffix.get(c).copied().unwrap_or(0);
            c = usize::from(self.prefix.get(c).copied().unwrap_or(0));
        }
    }
}

/// LZW as TIFF has it: codes of 9 to 12 bits, the first bit first, and
/// the width growing one code early.
fn lzw(data: &[u8], size: usize) -> Vec<u8> {
    const CLEAR: usize = 256;
    const END: usize = 257;
    let mut table = Table::new();
    let mut out = Vec::with_capacity(size);
    let mut width = 9u32;
    let mut previous: Option<usize> = None;
    let (mut acc, mut held) = (0u32, 0u32);
    let mut bytes = data.iter();
    while out.len() < size {
        while held < width {
            let Some(&b) = bytes.next() else {
                return finish(out, size);
            };
            acc = (acc << 8) | u32::from(b);
            held += 8;
        }
        held -= width;
        let code = ((acc >> held) & ((1 << width) - 1)) as usize;
        acc &= (1 << held) - 1;
        if code == CLEAR {
            table.next = 258;
            (width, previous) = (9, None);
            continue;
        }
        if code == END {
            break;
        }
        match previous {
            Some(p) if code < table.next => table.add(p, table.first(code)),
            Some(p) if code == table.next => table.add(p, table.first(p)),
            None if code < 256 => {}
            _ => break,
        }
        table.write(code, &mut out);
        previous = Some(code);
        if table.next + 1 >= 1 << width && width < 12 {
            width += 1;
        }
    }
    finish(out, size)
}

fn finish(mut out: Vec<u8>, size: usize) -> Vec<u8> {
    out.truncate(size);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TIFF of one strip, little or big endian.
    fn tiff(
        little: bool,
        (width, height): (u16, u16),
        samples: u16,
        photometric: u16,
        compression: u16,
        predictor: u16,
        data: &[u8],
    ) -> Vec<u8> {
        let w16 = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let w32 = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut out = Vec::new();
        out.extend(if little { *b"II*\0" } else { *b"MM\0*" });
        out.extend(w32(8));
        let entries: Vec<(u16, u32)> = vec![
            (256, u32::from(width)),
            (257, u32::from(height)),
            (258, 8),
            (259, u32::from(compression)),
            (262, u32::from(photometric)),
            (273, 0), // set below
            (277, u32::from(samples)),
            (278, u32::from(height)),
            (279, data.len() as u32),
            (317, u32::from(predictor)),
        ];
        let start = 8 + 2 + entries.len() as u32 * 12 + 4;
        out.extend(w16(entries.len() as u16));
        for (tag, value) in entries {
            let value = if tag == 273 { start } else { value };
            out.extend(w16(tag));
            out.extend(w16(4));
            out.extend(w32(1));
            out.extend(w32(value));
        }
        out.extend(w32(0));
        out.extend(data);
        out
    }

    /// LZW codes of 9 bits, the first bit first.
    fn codes(codes: &[u16]) -> Vec<u8> {
        let mut out = Vec::new();
        let (mut acc, mut held) = (0u32, 0);
        for &c in codes {
            acc = (acc << 9) | u32::from(c);
            held += 9;
            while held >= 8 {
                held -= 8;
                out.push((acc >> held) as u8);
            }
        }
        if held > 0 {
            out.push((acc << (8 - held)) as u8);
        }
        out
    }

    #[test]
    fn b_090_tiff_pictures_are_read() {
        let rgb = [255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9];
        let want = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255];
        for little in [true, false] {
            let t = decode(&tiff(little, (2, 2), 3, 2, 1, 1, &rgb)).unwrap();
            assert_eq!((t.width, t.height), (2, 2));
            assert_eq!(t.rgba, want);
        }
        // PackBits: a literal of three bytes, then a run of nine.
        let packed = [2, 255, 0, 0, -8i8 as u8, 7];
        let t = decode(&tiff(true, (4, 1), 3, 2, 32773, 1, &packed)).unwrap();
        assert_eq!(&t.rgba[..8], &[255, 0, 0, 255, 7, 7, 7, 255]);
        // Deflate, with the horizontal predictor, of gray and alpha.
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut z, &[10, 200, 5, 0, 5, 55]).unwrap();
        let t = decode(&tiff(true, (3, 1), 2, 1, 8, 2, &z.finish().unwrap())).unwrap();
        assert_eq!(t.rgba, [10, 10, 10, 200, 15, 15, 15, 200, 20, 20, 20, 255]);
        // LZW: clear, A, B, AB (258), the end.
        let data = codes(&[256, 65, 66, 258, 257]);
        let t = decode(&tiff(false, (4, 1), 1, 0, 5, 1, &data)).unwrap();
        let gray: Vec<u8> = t.rgba.chunks(4).map(|p| p[0]).collect();
        assert_eq!(gray, [255 - 65, 255 - 66, 255 - 65, 255 - 66]);
        // KwKwK: A, then the code being made, AA.
        assert_eq!(lzw(&codes(&[256, 65, 258, 257]), 16), b"AAA");
        // Uncompressed, without the sizes of its strips.
        let mut bare = tiff(true, (2, 2), 3, 2, 1, 1, &rgb);
        let entry = bare.windows(2).position(|w| w == [23, 1]).unwrap();
        bare[entry] = 0xFF; // an entry not read
        assert_eq!(decode(&bare).unwrap().rgba, want);
        // A fourth sample is alpha, unless the file says it is other
        // data; alpha the colors were multiplied by is taken out.
        let mut tags = Tags {
            photometric: Some(2),
            ..Tags::default()
        };
        assert_eq!(colors(&tags, &[90, 80, 70, 0], 4).unwrap(), [90, 80, 70, 0]);
        tags.extra = Some(0);
        assert_eq!(
            colors(&tags, &[90, 80, 70, 0], 4).unwrap(),
            [90, 80, 70, 255]
        );
        tags.extra = Some(1);
        assert_eq!(
            colors(&tags, &[40, 20, 0, 128], 4).unwrap(),
            [79, 39, 0, 128]
        );
        // A tile larger than the picture gives none.
        let tiled = Tags {
            width: Some(1),
            height: Some(1),
            bits: vec![8],
            photometric: Some(1),
            tile_width: Some(4096),
            tile_height: Some(16),
            tile_offsets: vec![0],
            tile_counts: vec![1],
            ..Tags::default()
        };
        assert!(picture(&[0; 8], &tiled).is_none());
        let fitting = Tags {
            tile_width: Some(16),
            ..tiled
        };
        assert!(picture(&[0; 8], &fitting).is_some());
        // Broken or unread pictures give none.
        assert!(decode(b"II*\0").is_none());
        assert!(decode(&tiff(true, (2, 2), 4, 5, 1, 1, &[0; 16])).is_none());
        assert!(decode(&tiff(true, (2, 2), 3, 2, 7, 1, &rgb)).is_none());
        let mut cut = tiff(true, (2, 2), 3, 2, 1, 1, &rgb);
        cut.truncate(cut.len() - 4);
        assert!(decode(&cut).is_none());
    }
}

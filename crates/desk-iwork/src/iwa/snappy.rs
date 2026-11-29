// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The compression of the archives of current iWork files: a sequence of
//! chunks, each a byte 0, its length in three bytes, little-endian, and
//! a block of the raw format of Snappy, with no checksums.
//!
//! The raw format is documented by the Snappy project
//! (`format_description.txt`): the length of the block uncompressed, as a
//! varint, then elements that are either literals or copies of bytes
//! already written in the same block.

use crate::error::IworkError;

/// The bytes of an archive uncompressed, at most `limit` of them.
pub fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, IworkError> {
    let mut out = Vec::new();
    let mut rest = data;
    while let Some((&kind, after)) = rest.split_first() {
        let [a, b, c, tail @ ..] = after else {
            return Err(malformed("a chunk ends in its header"));
        };
        if kind != 0 {
            return Err(malformed("a chunk is not compressed with Snappy"));
        }
        let length = usize::from(*a) | usize::from(*b) << 8 | usize::from(*c) << 16;
        let block = tail
            .get(..length)
            .ok_or_else(|| malformed("a chunk is longer than the file"))?;
        block_into(block, &mut out, limit)?;
        rest = tail.get(length..).unwrap_or_default();
    }
    Ok(out)
}

fn malformed(why: &str) -> IworkError {
    IworkError::Malformed(format!("an archive is damaged: {why}"))
}

/// Uncompresses one block onto the end of `out`.
fn block_into(block: &[u8], out: &mut Vec<u8>, limit: usize) -> Result<(), IworkError> {
    let (expected, mut at) = varint(block).ok_or_else(|| malformed("a block has no length"))?;
    let start = out.len();
    let expected = usize::try_from(expected).unwrap_or(usize::MAX);
    if expected > limit.saturating_sub(start) {
        return Err(IworkError::TooLarge("an archive"));
    }
    out.reserve(expected.min(block.len().saturating_mul(8)));
    let byte = |at: usize| {
        block
            .get(at)
            .copied()
            .ok_or_else(|| malformed("a block ends early"))
    };
    while at < block.len() {
        let tag = byte(at)?;
        at += 1;
        let (length, offset) = match tag & 3 {
            0 => {
                let mut length = usize::from(tag >> 2);
                if length >= 60 {
                    let count = length - 59;
                    length = 0;
                    for i in 0..count {
                        length |= usize::from(byte(at + i)?) << (8 * i);
                    }
                    at += count;
                }
                let literal = block
                    .get(at..at.saturating_add(length + 1))
                    .ok_or_else(|| malformed("a literal is longer than its block"))?;
                if out.len() - start + literal.len() > expected {
                    return Err(malformed("a block is longer than it says"));
                }
                out.extend_from_slice(literal);
                at += literal.len();
                continue;
            }
            1 => {
                let offset = usize::from(tag >> 5) << 8 | usize::from(byte(at)?);
                at += 1;
                (usize::from((tag >> 2) & 7) + 4, offset)
            }
            2 => {
                let offset = usize::from(byte(at)?) | usize::from(byte(at + 1)?) << 8;
                at += 2;
                (usize::from(tag >> 2) + 1, offset)
            }
            _ => {
                let mut offset = 0;
                for i in 0..4 {
                    offset |= usize::from(byte(at + i)?) << (8 * i);
                }
                at += 4;
                (usize::from(tag >> 2) + 1, offset)
            }
        };
        if offset == 0 || offset > out.len() - start {
            return Err(malformed("a copy reaches before its block"));
        }
        if out.len() - start + length > expected {
            return Err(malformed("a block is longer than it says"));
        }
        // A copy may overlap what it writes, which repeats the bytes.
        let from = out.len() - offset;
        for i in 0..length {
            let b = out.get(from + i).copied().unwrap_or_default();
            out.push(b);
        }
    }
    if out.len() - start != expected {
        return Err(malformed("a block is shorter than it says"));
    }
    Ok(())
}

/// A varint at the start of `bytes`, and the number of its bytes.
pub(crate) fn varint(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for (i, &b) in bytes.iter().enumerate().take(10) {
        value |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some((value, i + 1));
        }
    }
    None
}

/// The bytes compressed as an archive of literals only, which every
/// reader takes: for the documents made by the tests and by tools.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 1000 + 16);
    // Blocks of 64 KiB, as iWork writes them.
    for chunk in data.chunks(1 << 16) {
        let mut block = Vec::with_capacity(chunk.len() + 8);
        super::proto::put_varint(&mut block, chunk.len() as u64);
        let n = chunk.len() - 1;
        if n < 60 {
            block.push((n as u8) << 2);
        } else if n < 1 << 8 {
            block.extend([60 << 2, n as u8]);
        } else {
            block.extend([61 << 2, n as u8, (n >> 8) as u8]);
        }
        block.extend_from_slice(chunk);
        let length = block.len();
        out.extend([0, length as u8, (length >> 8) as u8, (length >> 16) as u8]);
        out.extend(block);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_literals_and_copies() {
        // "abcabcabcd": the literal abc, a copy of 6 bytes at 3 back,
        // which overlaps itself, and the literal d.
        let block = [10, 2 << 2, b'a', b'b', b'c', 1 | (2 << 2), 3, 0, b'd'];
        let mut data = vec![0, block.len() as u8, 0, 0];
        data.extend(block);
        assert_eq!(decompress(&data, 100).unwrap(), b"abcabcabcd");
    }

    #[test]
    fn what_it_compresses_reads_back() {
        let text: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        assert_eq!(decompress(&compress(&text), usize::MAX).unwrap(), text);
        assert_eq!(decompress(&compress(b""), 10).unwrap(), b"");
    }

    #[test]
    fn refuses_damaged_blocks() {
        // A copy before the start of its block.
        let block = [4, 1, 5];
        let mut data = vec![0, block.len() as u8, 0, 0];
        data.extend(block);
        assert!(decompress(&data, 100).is_err());
        // More than the limit.
        assert!(matches!(
            decompress(&compress(&[0; 1000]), 10),
            Err(IworkError::TooLarge(_))
        ));
        // A chunk longer than the file.
        assert!(decompress(&[0, 9, 0, 0, 1], 100).is_err());
        assert!(decompress(&[0, 1], 100).is_err());
    }
}

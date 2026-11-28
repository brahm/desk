// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The bits of a block of U3D (ECMA-363, clause 10): read from the
//! lowest bit of each byte up, through an arithmetic decoder of sixteen
//! bits. Its numbers are symbols of a context: a static one, where each
//! of its symbols is as likely, or a dynamic one, which learns how often
//! each comes. A value outside what a context holds is escaped and read
//! as it is. While the decoder has read nothing, a byte is read as its
//! eight bits, which is how the blocks that are not meshes are read.

use crate::{Result, malformed};

/// A static context holds `context - STATIC_FULL` symbols.
const STATIC_FULL: u32 = 0x400;
/// The contexts from here up are not contexts: their values are read as
/// they are.
const MAX_RANGE: u32 = STATIC_FULL + 0x3FFF;
/// The dynamic contexts, those under [`STATIC_FULL`] but 0.
const DYNAMIC: usize = STATIC_FULL as usize + 1;
/// The total of the counts of a dynamic context at which they are halved.
const ELEPHANT: u32 = 0x1FFF;
/// The greatest symbol a dynamic context counts.
const MAX_SYMBOL: u32 = 0xFFFF;
/// How far past its end a block may be read, as the decoder looks ahead
/// of what it takes; more is a broken block.
const SLACK: usize = 64;

/// How often each symbol of a dynamic context came, in a tree of sums
/// (Fenwick's) to find a symbol by its frequency in steps of its log.
struct Histogram {
    counts: Vec<u32>,
    tree: Vec<u32>,
    total: u32,
}

impl Histogram {
    fn new() -> Self {
        let mut h = Self {
            counts: vec![0; 64],
            tree: vec![0; 65],
            total: 0,
        };
        h.bump(0, 1);
        h
    }

    fn bump(&mut self, symbol: usize, by: u32) {
        if let Some(c) = self.counts.get_mut(symbol) {
            *c += by;
        }
        self.total += by;
        let mut i = symbol + 1;
        while let Some(t) = self.tree.get_mut(i) {
            *t += by;
            i += i.isolate_lowest_one();
        }
    }

    fn rebuild(&mut self) {
        self.tree = vec![0; self.counts.len() + 1];
        self.total = 0;
        let counts = std::mem::take(&mut self.counts);
        self.counts = vec![0; counts.len()];
        for (s, &c) in counts.iter().enumerate() {
            if c > 0 {
                self.bump(s, c);
            }
        }
    }

    /// The counts of the symbols under this one.
    fn below(&self, symbol: usize) -> u32 {
        let mut sum = 0;
        let mut i = symbol.min(self.counts.len());
        while i > 0 {
            sum += self.tree.get(i).copied().unwrap_or(0);
            i &= i - 1;
        }
        sum
    }

    /// The symbol whose interval of frequencies holds `f`: 0 when none.
    fn find(&self, f: u32) -> usize {
        if f >= self.total {
            return 0;
        }
        let (mut at, mut left) = (0usize, f);
        let mut step = self.counts.len().next_power_of_two();
        while step > 0 {
            if let Some(&t) = self.tree.get(at + step)
                && t <= left
            {
                at += step;
                left -= t;
            }
            step >>= 1;
        }
        at
    }

    fn add(&mut self, symbol: u32) {
        if symbol > MAX_SYMBOL {
            return;
        }
        if self.total >= ELEPHANT {
            for c in &mut self.counts {
                *c >>= 1;
            }
            if let Some(c) = self.counts.first_mut() {
                *c += 1;
            }
            self.rebuild();
        }
        let s = symbol as usize;
        if s >= self.counts.len() {
            self.counts.resize((s + 1).next_power_of_two(), 0);
            self.rebuild();
        }
        self.bump(s, 1);
    }
}

/// The bits of one block, and the state of its decoder.
pub(super) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    low: u32,
    high: u32,
    underflow: usize,
    /// No value is compressed: each is read as it is.
    plain: bool,
    contexts: Vec<Option<Box<Histogram>>>,
    /// How many more symbols may be read.
    budget: u64,
}

impl<'a> Bits<'a> {
    /// The bits of a block, of which up to `budget` symbols may be read.
    pub(super) fn new(data: &'a [u8], plain: bool, budget: u64) -> Self {
        Self {
            data,
            at: 0,
            low: 0,
            high: 0xFFFF,
            underflow: 0,
            plain,
            contexts: Vec::new(),
            budget,
        }
    }

    /// How many more symbols may be read.
    pub(super) fn budget(&self) -> u64 {
        self.budget
    }

    /// Moves on to the next word of four bytes.
    pub(super) fn align(&mut self) {
        self.at = self.at.div_ceil(32) * 32;
    }

    /// The bytes after those read.
    pub(super) fn rest(&self) -> &'a [u8] {
        self.data.get(self.at.div_ceil(8)..).unwrap_or(&[])
    }

    fn bit_at(&self, at: usize) -> u32 {
        self.data
            .get(at / 8)
            .map_or(0, |b| u32::from(b >> (at % 8) & 1))
    }

    /// Moves on by bits, checking that the block was not read far past
    /// its end.
    fn advance(&mut self, by: usize) -> Result<()> {
        self.at += by;
        if self.at > self.data.len() * 8 + SLACK {
            return Err(malformed("a U3D block read past its end"));
        }
        Ok(())
    }

    fn histogram(&mut self, context: u32) -> &mut Histogram {
        let i = context as usize;
        if self.contexts.len() <= i {
            self.contexts.resize_with(i + 1, || None);
        }
        // The vector was just made long enough.
        #[allow(clippy::indexing_slicing)]
        self.contexts[i].get_or_insert_with(|| Box::new(Histogram::new()))
    }

    /// A symbol of a context: one of `count` as likely when `count` is
    /// given, or of the dynamic context `context`.
    fn symbol(&mut self, context: u32, count: Option<u32>) -> Result<u32> {
        // A symbol can take no bit at all: a file could make the decoder
        // read for ever without this.
        self.budget = self.budget.checked_sub(1).ok_or(crate::Error::TooLarge)?;
        // The code: a bit, then fifteen after those the underflow put
        // off, the first of them the highest.
        let mut code = self.bit_at(self.at);
        let from = self.at + 1 + self.underflow;
        for i in 0..15 {
            code = code << 1 | self.bit_at(from + i);
        }
        let range = self.high + 1 - self.low;
        if code < self.low || code > self.high {
            return Err(malformed("a U3D block whose code is out of its range"));
        }
        let (value, below, freq, total) = match count {
            Some(total) => {
                let f = (total * (1 + code - self.low) - 1) / range;
                if f >= total {
                    return Err(malformed("a U3D symbol out of its context"));
                }
                (f + 1, f, 1, total)
            }
            None => {
                let low = self.low;
                let h = self.histogram(context);
                let total = h.total;
                let f = (total * (1 + code - low) - 1) / range;
                let s = h.find(f);
                let below = h.below(s);
                let freq = h.counts.get(s).copied().unwrap_or(0);
                if freq == 0 {
                    return Err(malformed("a U3D symbol out of its context"));
                }
                h.add(s as u32);
                (s as u32, below, freq, total)
            }
        };
        let mut high = (self.low + range * (below + freq) / total).wrapping_sub(1);
        let mut low = self.low + range * below / total;
        if high < low || high > 0xFFFF {
            return Err(malformed("a U3D block whose code is out of its range"));
        }
        // The bits that the low and the high now share are taken.
        let mut taken = 0;
        while (low ^ high) & 0x8000 == 0 {
            low = (low & 0x7FFF) << 1;
            high = (high & 0x7FFF) << 1 | 1;
            taken += 1;
        }
        if taken > 0 {
            taken += self.underflow;
            self.underflow = 0;
        }
        // Then those of an underflow, put off until the range is known.
        while low & 0x4000 != 0 && high & 0x4000 == 0 {
            low = (low & 0x8000) | (low & 0x3FFF) << 1;
            high = (high & 0x8000) | (high & 0x3FFF) << 1 | 1;
            self.underflow += 1;
            if self.underflow > self.data.len() * 8 + SLACK {
                return Err(malformed("a U3D block read past its end"));
            }
        }
        self.low = low;
        self.high = high;
        self.advance(taken)?;
        Ok(value)
    }

    pub(super) fn u8(&mut self) -> Result<u8> {
        if self.high == 0xFFFF && self.low == 0 && self.underflow == 0 {
            let mut v = 0u8;
            for i in 0..8 {
                v |= (self.bit_at(self.at + i) as u8) << i;
            }
            self.advance(8)?;
            return Ok(v);
        }
        let s = self.symbol(0, Some(256))? - 1;
        Ok((s as u8).reverse_bits())
    }

    pub(super) fn u16(&mut self) -> Result<u16> {
        let lo = self.u8()?;
        let hi = self.u8()?;
        Ok(u16::from_le_bytes([lo, hi]))
    }

    pub(super) fn u32(&mut self) -> Result<u32> {
        let lo = self.u16()?;
        let hi = self.u16()?;
        Ok(u32::from(lo) | u32::from(hi) << 16)
    }

    pub(super) fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub(super) fn string(&mut self) -> Result<String> {
        let n = self.u16()?;
        let mut bytes = Vec::with_capacity(usize::from(n));
        for _ in 0..n {
            bytes.push(self.u8()?);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A value of a context, as `raw` reads it when it is not compressed
    /// or is escaped.
    fn compressed(&mut self, context: u32, raw: fn(&mut Self) -> Result<u32>) -> Result<u32> {
        if self.plain || context == 0 || context >= MAX_RANGE {
            return raw(self);
        }
        let count = (context > STATIC_FULL).then(|| context - STATIC_FULL);
        let s = self.symbol(context, count)?;
        if s != 0 {
            return Ok(s - 1);
        }
        let v = raw(self)?;
        if count.is_none() && (context as usize) < DYNAMIC {
            self.histogram(context).add(v.wrapping_add(1));
        }
        Ok(v)
    }

    pub(super) fn cu32(&mut self, context: u32) -> Result<u32> {
        self.compressed(context, Self::u32)
    }

    pub(super) fn cu16(&mut self, context: u32) -> Result<u32> {
        self.compressed(context, |b| b.u16().map(u32::from))
    }

    pub(super) fn cu8(&mut self, context: u32) -> Result<u32> {
        self.compressed(context, |b| b.u8().map(u32::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_read_as_they_are_before_anything_is_compressed() {
        let mut b = Bits::new(&[0x55, 0x33, 0x44, 0x00, 2, 0, b'h', b'i'], false, 0);
        assert_eq!(b.u32().unwrap(), 0x0044_3355);
        assert_eq!(b.string().unwrap(), "hi");
    }

    #[test]
    fn a_histogram_finds_a_symbol_by_its_frequency() {
        let mut h = Histogram::new();
        h.add(3);
        h.add(3);
        h.add(200);
        // 0 once, 3 twice, 200 once.
        assert_eq!(h.total, 4);
        assert_eq!(h.find(0), 0);
        assert_eq!(h.find(1), 3);
        assert_eq!(h.find(2), 3);
        assert_eq!(h.find(3), 200);
        assert_eq!(h.below(200), 3);
        assert_eq!(h.below(4), 3);
    }

    #[test]
    fn a_histogram_halves_its_counts_when_full() {
        let mut h = Histogram::new();
        for _ in 0..ELEPHANT {
            h.add(1);
        }
        // 0 once and 1 that many times, halved: 0 then once, and 1 one
        // more after.
        assert!(h.total < ELEPHANT);
        assert_eq!(h.counts[0], 1);
        assert_eq!(h.counts[1], (ELEPHANT - 1) / 2 + 1);
    }
}

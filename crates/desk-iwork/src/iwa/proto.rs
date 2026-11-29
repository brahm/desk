// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The encoding of Protocol Buffers, in which the objects of current
//! iWork files are written, as Google documents it ("Encoding", on
//! protobuf.dev): each field a key, its number and its wire type, and a
//! value. The reader knows no schema: the meaning of each field number is
//! in the readers of the objects, from public third-party documentation.

use crate::iwa::snappy::varint;

/// A value as it is on the wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wire<'a> {
    /// A varint: an integer, an enumeration or a flag.
    Varint(u64),
    /// Eight bytes: a double or a fixed 64-bit integer.
    Fixed64(u64),
    /// A length and its bytes: a string, bytes or a message.
    Bytes(&'a [u8]),
    /// Four bytes: a float or a fixed 32-bit integer.
    Fixed32(u32),
}

/// A message, read field by field as it is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Message<'a> {
    bytes: &'a [u8],
}

impl<'a> Message<'a> {
    /// The message of these bytes.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Its fields in order, up to the first that cannot be read.
    pub fn fields(&self) -> Fields<'a> {
        Fields { rest: self.bytes }
    }

    /// The last value of a field, which wins for a field that is not
    /// repeated.
    pub fn last(&self, number: u32) -> Option<Wire<'a>> {
        self.fields()
            .filter(|(n, _)| *n == number)
            .map(|(_, w)| w)
            .last()
    }

    /// An integer, an enumeration or a flag.
    pub fn uint(&self, number: u32) -> Option<u64> {
        match self.last(number)? {
            Wire::Varint(v) => Some(v),
            _ => None,
        }
    }

    /// A flag.
    pub fn bool(&self, number: u32) -> Option<bool> {
        self.uint(number).map(|v| v != 0)
    }

    /// A signed integer of the zigzag encoding (`sint32`, `sint64`).
    pub fn sint(&self, number: u32) -> Option<i64> {
        self.uint(number)
            .map(|v| ((v >> 1) as i64) ^ -((v & 1) as i64))
    }

    /// A float.
    pub fn float(&self, number: u32) -> Option<f32> {
        match self.last(number)? {
            Wire::Fixed32(v) => Some(f32::from_bits(v)).filter(|f| f.is_finite()),
            _ => None,
        }
    }

    /// A double.
    pub fn double(&self, number: u32) -> Option<f64> {
        match self.last(number)? {
            Wire::Fixed64(v) => Some(f64::from_bits(v)).filter(|f| f.is_finite()),
            _ => None,
        }
    }

    /// Bytes.
    pub fn bytes(&self, number: u32) -> Option<&'a [u8]> {
        match self.last(number)? {
            Wire::Bytes(b) => Some(b),
            _ => None,
        }
    }

    /// A string, when it is UTF-8.
    pub fn string(&self, number: u32) -> Option<&'a str> {
        std::str::from_utf8(self.bytes(number)?).ok()
    }

    /// A message.
    pub fn message(&self, number: u32) -> Option<Message<'a>> {
        self.bytes(number).map(Message::new)
    }

    /// Each message of a repeated field.
    pub fn messages(self, number: u32) -> impl Iterator<Item = Message<'a>> + 'a {
        self.fields().filter_map(move |(n, w)| match w {
            Wire::Bytes(b) if n == number => Some(Message::new(b)),
            _ => None,
        })
    }

    /// Each integer of a repeated field, packed or not.
    pub fn uints(&self, number: u32) -> Vec<u64> {
        let mut out = Vec::new();
        for (n, w) in self.fields() {
            match w {
                Wire::Varint(v) if n == number => out.push(v),
                Wire::Bytes(mut packed) if n == number => {
                    while let Some((v, used)) = varint(packed) {
                        out.push(v);
                        packed = packed.get(used..).unwrap_or_default();
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Each float of a repeated field, packed or not.
    pub fn floats(&self, number: u32) -> Vec<f32> {
        let mut out = Vec::new();
        for (n, w) in self.fields() {
            match w {
                Wire::Fixed32(v) if n == number => out.push(f32::from_bits(v)),
                Wire::Bytes(packed) if n == number => out.extend(
                    packed
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_bits(u32::from_le_bytes(*b))),
                ),
                _ => {}
            }
        }
        out.into_iter()
            .map(|f| if f.is_finite() { f } else { 0.0 })
            .collect()
    }

    /// Each string of a repeated field, with the replacement character
    /// for what is not UTF-8, so that the others keep their places.
    pub fn strings(&self, number: u32) -> Vec<String> {
        self.fields()
            .filter_map(|(n, w)| match w {
                Wire::Bytes(b) if n == number => Some(String::from_utf8_lossy(b).into_owned()),
                _ => None,
            })
            .collect()
    }

    /// The identifier of the object that a reference names
    /// (`TSP.Reference`, whose field 1 is the identifier).
    pub fn reference(&self, number: u32) -> Option<u64> {
        self.message(number)?.uint(1)
    }
}

/// The fields of a message.
#[derive(Clone, Debug)]
pub struct Fields<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Fields<'a> {
    type Item = (u32, Wire<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        let (key, used) = varint(self.rest)?;
        let rest = self.rest.get(used..)?;
        let number = u32::try_from(key >> 3).ok().filter(|n| *n > 0);
        let (wire, used) = match key & 7 {
            0 => {
                let (v, used) = varint(rest)?;
                (Wire::Varint(v), used)
            }
            1 => {
                let b: [u8; 8] = rest.get(..8)?.try_into().ok()?;
                (Wire::Fixed64(u64::from_le_bytes(b)), 8)
            }
            2 => {
                let (length, used) = varint(rest)?;
                let length = usize::try_from(length).ok()?;
                let bytes = rest.get(used..used.checked_add(length)?)?;
                (Wire::Bytes(bytes), used + length)
            }
            5 => {
                let b: [u8; 4] = rest.get(..4)?.try_into().ok()?;
                (Wire::Fixed32(u32::from_le_bytes(b)), 4)
            }
            // Groups, long out of use, and what is no wire type.
            _ => {
                self.rest = &[];
                return None;
            }
        };
        let Some(number) = number else {
            self.rest = &[];
            return None;
        };
        self.rest = rest.get(used..).unwrap_or_default();
        Some((number, wire))
    }
}

/// Puts a varint at the end of `out`.
pub(crate) fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A message being written, for the documents of the tests and of tools.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// An empty message.
    pub fn new() -> Self {
        Self::default()
    }

    fn key(&mut self, number: u32, wire: u8) {
        put_varint(&mut self.bytes, u64::from(number) << 3 | u64::from(wire));
    }

    /// Adds an integer, an enumeration or a flag.
    pub fn uint(mut self, number: u32, value: u64) -> Self {
        self.key(number, 0);
        put_varint(&mut self.bytes, value);
        self
    }

    /// Adds a flag.
    pub fn bool(self, number: u32, value: bool) -> Self {
        self.uint(number, u64::from(value))
    }

    /// Adds a float.
    pub fn float(mut self, number: u32, value: f32) -> Self {
        self.key(number, 5);
        self.bytes.extend(value.to_le_bytes());
        self
    }

    /// Adds a double.
    pub fn double(mut self, number: u32, value: f64) -> Self {
        self.key(number, 1);
        self.bytes.extend(value.to_le_bytes());
        self
    }

    /// Adds bytes, or a string.
    pub fn bytes(mut self, number: u32, value: &[u8]) -> Self {
        self.key(number, 2);
        put_varint(&mut self.bytes, value.len() as u64);
        self.bytes.extend_from_slice(value);
        self
    }

    /// Adds a string.
    pub fn string(self, number: u32, value: &str) -> Self {
        self.bytes(number, value.as_bytes())
    }

    /// Adds a message.
    pub fn message(self, number: u32, value: &Writer) -> Self {
        self.bytes(number, &value.bytes)
    }

    /// Adds a reference to the object with this identifier.
    pub fn reference(self, number: u32, id: u64) -> Self {
        self.message(number, &Writer::new().uint(1, id))
    }

    /// The bytes of the message.
    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes() {
        let inner = Writer::new().uint(1, 7);
        let bytes = Writer::new()
            .uint(1, 300)
            .float(2, 1.5)
            .string(3, "héllo")
            .message(4, &inner)
            .message(4, &Writer::new().uint(1, 8))
            .double(5, -2.25)
            .uint(6, 3)
            .bool(7, true)
            .finish();
        let m = Message::new(&bytes);
        assert_eq!(m.uint(1), Some(300));
        assert_eq!(m.float(2), Some(1.5));
        assert_eq!(m.string(3), Some("héllo"));
        assert_eq!(m.reference(4), Some(8));
        assert_eq!(
            m.messages(4).filter_map(|m| m.uint(1)).collect::<Vec<_>>(),
            [7, 8]
        );
        assert_eq!(m.double(5), Some(-2.25));
        assert_eq!(m.sint(6), Some(-2));
        assert_eq!(m.bool(7), Some(true));
        assert_eq!(m.uint(9), None);
        // A field of another wire type is not taken for this one.
        assert_eq!(m.float(1), None);
    }

    #[test]
    fn reads_repeated_fields_packed_or_not() {
        let mut packed = Vec::new();
        put_varint(&mut packed, 3);
        put_varint(&mut packed, 300);
        let floats: Vec<u8> = [1.5f32, 2.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let bytes = Writer::new()
            .uint(1, 1)
            .bytes(1, &packed)
            .bytes(2, &floats)
            .float(2, 4.0)
            .string(3, "a")
            .bytes(3, &[0xff])
            .finish();
        let m = Message::new(&bytes);
        assert_eq!(m.uints(1), [1, 3, 300]);
        assert_eq!(m.floats(2), [1.5, 2.0, 4.0]);
        assert_eq!(m.strings(3), ["a", "\u{fffd}"]);
    }

    #[test]
    fn stops_at_what_it_cannot_read() {
        // A length past the end, and a group.
        let m = Message::new(&[0x08, 0x01, 0x12, 0x7f, 0x00]);
        assert_eq!(m.fields().count(), 1);
        let m = Message::new(&[0x0b, 0x08, 0x01]);
        assert_eq!(m.fields().count(), 0);
        let m = Message::new(&[0xff; 12]);
        assert_eq!(m.fields().count(), 0);
    }
}

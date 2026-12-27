# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes DeskVariable.ttf, a font with an axis of weight for the tests.

It has the letter H, the hyphen and the full stop, all drawn as a rectangle:
0.1 em wide in 0.3 em at the weight 400, and 0.4 em wide in 0.6 em at 900.
Every other character is missing. It needs only the library of Python."""

import pathlib
import struct

NAME = "Desk Variable"
EM = 1000
CHARACTERS = "-.H"
WIDER = 300  # What the weight 900 adds to the letter and to its width.
CORNERS = [(100, 0), (100, 700), (200, 700), (200, 0)]


def glyph():
    xs, ys = zip(*CORNERS)
    head = struct.pack(">hhhhh", 1, min(xs), min(ys), max(xs), max(ys))
    head += struct.pack(">HH", len(CORNERS) - 1, 0) + b"\1" * len(CORNERS)
    for values in (xs, ys):
        before = 0
        for value in values:
            head += struct.pack(">h", value - before)
            before = value
    return head + b"\0" * (-len(head) % 4)


def variation():
    """The corners at the right, and the end of the letter, move with the axis."""
    across = [WIDER if x == 200 else 0 for x, _ in CORNERS] + [0, WIDER, 0, 0]
    data = b"\0" + bytes([0x40 | len(across) - 1])
    data += struct.pack(f">{len(across)}h", *across)
    data += bytes([0x80 | len(across) - 1])
    # One tuple, with its own peak at the end of the axis, for every point.
    head = struct.pack(">HHHHH", 1, 10, len(data), 0x8000 | 0x2000, 0x4000)
    return head + data + b"\0" * (-len(head + data) % 4)


def tables():
    outline, moves = glyph(), variation()
    names = {1: NAME, 2: "Regular", 4: NAME, 6: NAME.replace(" ", ""), 256: "Weight"}
    texts = {key: text.encode("utf-16-be") for key, text in names.items()}
    records, at = b"", 0
    for key, text in texts.items():
        records += struct.pack(">HHHHHH", 3, 1, 0x409, key, len(text), at)
        at += len(text)
    segments = [(ord(c), 1 - ord(c)) for c in CHARACTERS] + [(0xFFFF, 1)]
    count = 2 * len(segments)
    near = 2 ** (len(segments).bit_length())  # The largest power of 2, twice.
    ends = b"".join(struct.pack(">H", code) for code, _ in segments)
    deltas = b"".join(struct.pack(">H", delta & 0xFFFF) for _, delta in segments)
    subtable = struct.pack(
        ">HHHHHHH", 4, 16 + 4 * count, 0, count, near, len(segments).bit_length() - 1, count - near
    )
    subtable += ends + b"\0\0" + ends + deltas + b"\0" * count
    return {
        b"OS/2": struct.pack(
            ">HhHHHhhhhhhhhhhh10sIIII4sHHHhhhHHIIhhHHH",
            4, 300, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0,
            b"\0" * 10, 1, 0, 0, 0, b"Desk", 0x40, ord("-"), ord("H"),
            800, -200, 0, 800, 200, 1, 0, 500, 700, 0, ord("H"), 0,
        ),
        b"cmap": struct.pack(">HHHHI", 0, 1, 3, 1, 12) + subtable,
        b"fvar": struct.pack(">HHHHHHHH", 1, 0, 16, 2, 1, 20, 0, 8)
        + b"wght" + struct.pack(">iiiHH", 100 << 16, 400 << 16, 900 << 16, 0, 256),
        b"glyf": outline,
        b"gvar": struct.pack(">HHHHIHHI", 1, 0, 1, 0, 32, 2, 1, 32)
        + struct.pack(">III", 0, 0, len(moves)) + moves,
        b"head": struct.pack(
            ">IIIIHHqqhhhhHHhhh",
            0x10000, 0x10000, 0, 0x5F0F3CF5, 3, EM, 0, 0,
            100, 0, 200, 700, 0, 8, 2, 1, 0,
        ),
        b"hhea": struct.pack(
            ">IhhhHhhhhhhhhhhhH",
            0x10000, 800, -200, 0, 300, 100, 100, 200, 1, 0, 0, 0, 0, 0, 0, 0, 2,
        ),
        b"hmtx": struct.pack(">HhHh", 300, 0, 300, 100),
        b"loca": struct.pack(">III", 0, 0, len(outline)),
        b"maxp": struct.pack(">IH", 0x10000, 2)
        + struct.pack(">13H", 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": struct.pack(">HHH", 0, len(texts), 6 + len(records))
        + records + b"".join(texts.values()),
        b"post": struct.pack(">IIhhIIIII", 0x30000, 0, -75, 50, 0, 0, 0, 0, 0),
    }


def total(data):
    data += b"\0" * (-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}I", data)) & 0xFFFFFFFF


def font():
    parts = sorted(tables().items())
    head = struct.pack(">IHHHH", 0x10000, len(parts), 128, 3, 16 * len(parts) - 128)
    at, body = 12 + 16 * len(parts), b""
    for tag, data in parts:
        head += tag + struct.pack(">III", total(data), at + len(body), len(data))
        body += data + b"\0" * (-len(data) % 4)
    whole = bytearray(head + body)
    place = whole.index(struct.pack(">I", 0x5F0F3CF5)) - 4
    whole[place : place + 4] = struct.pack(">I", (0xB1B0AFBA - total(bytes(whole))) & 0xFFFFFFFF)
    return bytes(whole)


if __name__ == "__main__":
    pathlib.Path(__file__).with_name("DeskVariable.ttf").write_bytes(font())

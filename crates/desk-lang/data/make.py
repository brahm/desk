#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes the readings of Chinese characters: japanese.txt.gz and
mandarin.txt.gz. README.md says from what.

    python3 -I make.py unidic_lite/dicdir/sys.dic

It takes about two minutes, and needs `uconv`, of ICU, in the path.
"""

import csv
import gzip
import re
import struct
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).parent
HAN = "\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff々〆"
KANJI = re.compile(f"[{HAN}ヶ]")
WORD = re.compile(f"^[{HAN}ぁ-んァ-ヶー]+$")
KANA = re.compile("^[ァ-ヶー]+$")
LONGEST = 12
# What the sounds of a word before it change is not a reading to start with.
CHANGED = {"濁音形", "半濁音形", "促音形"}
CHANGED_COST = 6000
# The reading after another word that the costs alone get wrong: 日曜日 and
# 中国人.
AFTER = {"日": "び", "人": "じん"}


def hiragana(text):
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in text)


def entries(path):
    """Each word of a dictionary of MeCab, with its costs and features."""
    data = Path(path).read_bytes()
    fields = struct.unpack_from("<10I", data, 0)
    size_of_trie, size_of_tokens = fields[6], fields[7]
    trie = 72
    tokens = trie + size_of_trie
    features = tokens + size_of_tokens
    units = [
        struct.unpack_from("<iI", data, at) for at in range(trie, tokens, 8)
    ]
    # A double array: each node has the place of its children, and each
    # child the place of the node it is of.
    stack = [(units[0][0], b"")]
    while stack:
        base, word = stack.pop()
        if units[base][1] == base and units[base][0] < 0:
            value = -units[base][0] - 1
            found = []
            for n in range(value & 0xFF):
                at = tokens + 16 * ((value >> 8) + n)
                _, _, _, cost, feature, _ = struct.unpack_from("<HHHhII", data, at)
                start = features + feature
                text = data[start : data.index(b"\0", start)].decode()
                found.append((cost, next(csv.reader([text]))))
            yield word.decode(), found
        for byte in range(256):
            child = base + byte + 1
            if child < len(units) and units[child][1] == base:
                stack.append((units[child][0], word + bytes([byte])))


def read(text, words, after):
    """The reading of a text by the longest words, as readings.rs has it."""
    out, at = "", 0
    while at < len(text):
        if not KANJI.match(text[at]):
            out += hiragana(text[at])
            at += 1
            continue
        for end in range(min(len(text), at + LONGEST), at, -1):
            word = text[at:end]
            if word in words:
                out += after.get(word, words[word]) if at else words[word]
                at = end
                break
        else:
            return None
    return out


def japanese(path):
    words, after = {}, {}
    for word, found in entries(path):
        if not KANJI.search(word) or not WORD.match(word):
            continue
        readings = []
        for cost, f in found:
            # The class, the origin, the inflection and the kana of a word.
            if len(f) < 18 or f[13].startswith("文語") or f[0] == "記号":
                continue
            if KANA.match(f[17]):
                cost += CHANGED_COST if f[16] in CHANGED else 0
                readings.append((cost, hiragana(f[17]), f))
        if not readings:
            continue
        readings.sort(key=lambda r: r[0])
        words[word] = readings[0][1]
        if len(word) == 1:
            joined = [r for r in readings if r[2][0] in ("接尾辞", "接頭辞")]
            joined = joined or [r for r in readings if r[2][12] == "漢"]
            joined = AFTER.get(word) or (joined and joined[0][1])
            if joined and joined != words[word]:
                after[word] = joined
    # A word whose parts already give its reading takes no place.
    kept = {}
    for word in sorted(words, key=lambda w: (len(w), w)):
        if len(word) == 1 or read(word, kept, after) != words[word]:
            kept[word] = words[word]
    return [
        " ".join(filter(None, (word, kept[word], after.get(word)))) for word in kept
    ]


def mandarin():
    blocks = ((0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xF900, 0xFAFF))
    characters = [chr(c) for start, end in blocks for c in range(start, end + 1)]
    out = subprocess.run(
        ["uconv", "-f", "utf8", "-t", "utf8", "-x", "Han-Latin; NFC"],
        input="\n".join(characters).encode(),
        capture_output=True,
        check=True,
    ).stdout.decode()
    lines = zip(characters, out.split("\n"), strict=True)
    return [f"{c} {r.strip()}" for c, r in lines if r.strip() and ord(r.strip()[0]) < 0x2000]


def write(name, lines):
    # In the order of the bytes, which the search counts on.
    text = "\n".join(sorted(lines, key=lambda line: line.split(" ")[0].encode()))
    (HERE / name).write_bytes(gzip.compress(text.encode(), 9, mtime=0))


write("japanese.txt.gz", japanese(sys.argv[1]))
write("mandarin.txt.gz", mandarin())

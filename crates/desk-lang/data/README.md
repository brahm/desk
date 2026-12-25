<!--
SPDX-FileCopyrightText: 2026 Desk contributors
SPDX-License-Identifier: CC0-1.0
-->

# The readings of Chinese characters

The phonetic guide suggests a reading for the text selected
(`src/readings.rs`, D-195). `make.py` writes the two files that it reads.
Each has a word a line, in the order of its bytes, with its readings.

- `japanese.txt.gz` has words of Japanese in hiragana, from
  [UniDic](https://clrd.ninjal.ac.jp/unidic/) 2.1.2, copyright (c)
  2011-2017 The UniDic Consortium, under the BSD licence
  (`LICENSES/BSD-3-Clause.txt`). The package `unidic-lite` 1.0.8 of PyPI
  has its `sys.dic`. A word whose parts already give its reading is left
  out. A second reading is the one that a character takes after others.
- `mandarin.txt.gz` has Chinese characters in pinyin, as the transform
  Han-Latin of ICU 78 writes them, from the
  [Unicode CLDR](https://cldr.unicode.org), copyright (c) 2004-2026
  Unicode, Inc., under the Unicode License v3
  (`LICENSES/Unicode-3.0.txt`).

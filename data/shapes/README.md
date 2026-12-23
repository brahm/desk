<!--
SPDX-FileCopyrightText: 2026 Desk contributors
SPDX-License-Identifier: CC0-1.0
-->

# The drawings of the shape library

`make.py` writes `outlines.txt` and `names/` from packages of others. It
says which versions, and how to run it. `categories.txt` says which
drawings Desk takes, and in which categories.

- `outlines.txt` has the drawings of
  [Fluent Emoji High Contrast](https://github.com/microsoft/fluentui-emoji),
  copyright (c) Microsoft Corporation, under the MIT licence
  (`LICENSES/MIT.txt`). Each became one path of lines and curves.
- `names/` has the names of the drawings and the words that find them,
  from the annotations of the [Unicode CLDR](https://cldr.unicode.org),
  copyright (c) 2001-2026 Unicode, Inc., under the Unicode License v3
  (`LICENSES/Unicode-3.0.txt`).

The names have a capital letter at the start, as Desk writes its own.
Esperanto and Occitan have no names in the CLDR (B-282).

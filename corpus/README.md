# Corpus

The reference corpus of Desk: what Desk must do the same as iWork. The
target is iWork 16.0 (D-045). Desk also keeps the features that only
iWork '09 has (D-002), and those are compared on the Lion virtual machine
(D-020). The rows that say what Desk builds, and when, are in the
[inventory](../docs/inventory/README.md).

This page gives no count of rows, because each phase adds some. To count
those of a file, run `grep -c -v '^#'` on it and take away one, the line
of titles.

## The matrices

A row of a matrix is one behaviour, with what Desk must do. The tests cite
its id.

- `matrix.tsv` is that of Desk Writer, `slides-matrix.tsv` that of Desk
  Slides, and `tables-matrix.tsv` that of Desk Tables.
- They began with the surveys of Pages, Keynote and Numbers '09. The
  letters of an id say where a row comes from when it is another source:

| Letters | Source |
| --- | --- |
| `IOP` | The integration among the three apps |
| `GNM`, `KGNM`, `NGNM` | What the GNOME HIG and the desktop ask |
| `VMI`, `KVMI`, `NVMI` | The commands seen on the Lion virtual machine |
| `PXV`, `KXVI`, `NXVI` | The features of the current iWork that '09 lacks |
| `REV` | The review of Pages, written again from Pages 15.4 (D-003) |

- The column `phase` names the phase that completes the row. A number is a
  phase of the first plan, and letters, such as `W1`, are a phase of the
  [roadmap](../docs/roadmap.md).
- The column `gnome` says how Desk adapts the row to GNOME, where a
  decision changed its form. The row passes when Desk does it that way.
- The column `shared` of Slides and Tables names the rows of the other
  matrices that describe the same feature.

## The surveys

`pages-survey.tsv`, `keynote-survey.tsv` and `numbers-survey.tsv` list
what the screens of iWork 16.0 show, item by item. Each row has the rows
of the inventory it belongs to, and a verdict: the same, different,
absent, moved, or changed by a decision. The evidence of the verdict is
beside it. What is different or absent names its backlog row.

- `shared-functions.tsv` names the functions that two or three apps share,
  and the component that builds each (D-058).
- `code-validation.tsv` compares each function with the code, from the
  surveys and the backlog. `inventory/shared.py --write` makes it again.
- `inventory/build.py` is the script that first built the inventory.

## The reviews by eye

- `mac-review.tsv` lists the rows of the inventory that were compared with
  iWork 15.4 on the maker's Mac. The verdict is the same, another form set
  by a decision, or a gap with its backlog row.
- `vm-review.tsv` lists the rows that were compared with Pages 4.3 on the
  Lion virtual machine. The parity report shows them as "reviewed on the
  Lion VM" when only tests check them otherwise.

## The cases

Each folder under `writer/` is a case. Its `case.toml` describes a short
document, and the Lion virtual machine adds the `.pages` file that
Pages '09 builds from the same description. `reference.pdf` is the PDF
that Pages 15.4 exported from that file on the maker's Mac, in November
2026. The current Pages opens the files of '09 as they are.

The cases use the blank template and free fonts, such as Liberation,
DejaVu and Noto. Both machines have them, so the comparison measures the
layout and not a change of font. The case of missing fonts (DOC-05) uses
the fonts of the Mac, which Desk replaces.

## A case

```toml
title = "Space before and after the paragraph"
rows = ["FMT-15"]
description = "Between two paragraphs the larger of the two spaces counts."

[page]                # a4 by default, or letter; landscape = true turns it
size = "a4"
margin_top = 72       # lengths in points

[defaults]            # the format of the default paragraph style
font = "Liberation Serif"
size = 12

[[paragraphs]]
text = "One line\nanother line"   # \n is a line break
space_after = 24

[[paragraphs]]
filler = 120          # 120 words of fixed filler text
repeat = 3            # three copies of the paragraph
align = "justify"

[[paragraphs]]
runs = [{ text = "Text in " }, { text = "bold", bold = true }]
```

A paragraph takes these keys:

- `align`, `space_before`, `space_after`, `first_line_indent`,
  `left_indent` and `right_indent`
- `line_spacing`: `{ multiple = 150 }`, `{ at_least = 14 }`,
  `{ exactly = 14 }` or `{ between = 4 }`
- `page_break_before`, `keep_with_next`, `keep_lines_together` and
  `widow_control`

A paragraph and a run take these:

- `font`, `size`, `bold`, `italic` and `color` (`#rrggbb`)
- `underline` and `strikethrough`: `single` or `double`
- `baseline`: `superscript` or `subscript`
- `capitalization`: `all_caps`, `small_caps` or `title`

A case passes when Desk puts the same words on the same pages as Pages,
each within `position_tolerance` points of its place (1.5 by default).
The share of pixels that differ is measured too, and fails the case only
when the case sets `pixel_tolerance`, in percent.

When the case has `case.pages`, Desk also imports that document, as
Pages saved it, and compares its layout with the same PDF. Both must
match: the first checks the layout, the second the reader of `.pages`
files.

## Documents of Pages

`fixtures/pages/` holds documents that Pages '09 saved on the Lion virtual
machine, each with its PDF, for what a `case.toml` cannot describe. There
is one for each row of the matrix that a saved document can hold.
[`manifest.tsv`](fixtures/pages/manifest.tsv) says which document shows
each row, and why the others have none. Desk reads only the format of
Pages '09, so no document is in the format of Pages '08.

Pages 15.4 exported most of the PDFs from the same documents on the
maker's Mac (D-020). These keep the PDF of Pages '09, and the manifest
says so:

- features that only Pages '09 has, such as the outline
- documents that Pages 15.4 lays out in another way, where Desk does not
  follow it yet
- documents that need fonts the Mac did not have, which are
  `justify-spacing` and `justify-space-limit` (B-023)
- `mod-12-template`, a template package that the export left out

Pages 15.4 draws each ligature in a span of its own that names its
letters, and Poppler reads it in the wrong place. The tests read such a
PDF after Cairo writes it again (`pdftocairo`). The ligature then stands
in its word.

Some documents serve a test of their own:

- `long-document.pages` has 41 pages of filler text, with sections,
  headers and footers, a table of contents, footnotes, pictures, columns
  and page breaks. The tests of `desk-testkit` check it against Pages.
- `justify-spacing.pages`, `justify-space-limit.pages` and
  `justify-cases.pages` have justified lines so narrow that Pages spreads
  their letters. The tests compare them with the PDF word by word
  (FMT-12). They bring their own [fonts](fixtures/fonts/README.md), so
  none need be installed.
- `lossy-import.pages` has one of each thing that Desk did not import when
  it was made. Desk reads all of them now.

The tests of `desk-filters` open every document, and check that the import
names what it leaves out.

## Running it

```sh
cargo run -p desk-testkit --bin desk-parity
```

This writes `report.md` and `report.json` in `target/parity`, and the PDF
of Desk for each case. The one made from `case.pages` goes in
`from-pages/`. A case with a reference has the diff images too: in red
what only Pages drew, in blue what only Desk drew. The CI keeps them as
the `parity-report` artifact.

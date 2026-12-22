# SF-15 and SF-16: export and print

Part 12 of [phase C1](../phases/C1.md). A document leaves Desk as a file
of another format, or on paper. The three apps do both from the same
code, and each app says which formats it writes.

## Goal

Export To is one dialog with a tab for each format, as the sheet of iWork
16.0 and as `writer/87-export` draws it. Print can take the pages selected
in the sidebar. The PDF can be read by those who use a screen reader.

## What exists

- Desk Writer had three dialogs, one for each format, and three copies of
  the code that writes the file. A write that failed left a broken file
  (B-197).
- The survey of Pages 16.0 found 13 rows of these dialogs absent or
  different (B-151).
- Print uses the print dialog of GNOME. Its tab of the document, with
  Print Comments and Print Page Backgrounds, was in the code and never
  showed (L-008). No test ran a print job (B-219).
- The PDF had no tags: a screen reader found letters on a page, with no
  headings, no tables and no descriptions.

## Acceptance criteria

The Export dialog:

- AC-1. Each item of Export To opens the one dialog in the tab of its
  format, and the format can be changed there (PS-1957). An app that
  writes one format has no tabs.
- AC-2. Save opens the Save dialog of GNOME, and the file is written
  there. Cancel in the Save dialog comes back to the dialog with what was
  chosen. When the file cannot be written, the app says why and the file
  that was there stays whole (B-197).
- AC-3. The PDF tab has Image Quality, with Best at first, Include
  Comments and the password. It says that Print has the choice of pages
  and of more than one page on a sheet (PS-1961).
- AC-4. In the PDF and Word tabs, Save is off while the password was not
  typed twice the same. The switch says what the password does (PS-1965).
- AC-5. The EPUB tab explains the layout that is chosen (PS-1970). The
  fixed layout has View As, with Single Page and Two Pages, and the book
  says so to the reader (PS-1971).
- AC-6. The category is typed or taken from a list of 31 (PS-1972). The
  language is taken from a list, and starts as that of the document, or
  as that of the system when the document names none (PS-1973). Embed
  Fonts is on at first (PS-1975).

Print:

- AC-7. The print dialog offers Selection while pages are selected in the
  sidebar, and prints those alone (PS-1982). The slide shown is always
  selected while the navigator shows (B-170).
- AC-8. The scale of Page Setup is in the print dialog, in its tab Page
  Setup, which GNOME gives (PS-1988).
- AC-9. A test runs a print job to a file, and one with a page that
  cannot be painted (B-219).

The PDF for a screen reader:

- AC-10. Advanced Options of the PDF tab, closed at first, has
  Accessibility, with Default, On and Off (PS-1966). On tags the whole
  document. Default leaves out the cells of tables of 10,000 cells or
  more, and Off tags nothing. A paragraph over two pages is one element,
  and an empty cell keeps its place in its row. The file says the
  language of the document.

## Out of this item

- Include Smart Annotations, in the PDF tab and in the print dialog, comes
  with the smart annotations, in W7 (W178, B-259).
- Excel, CSV and the PDF of Desk Tables come in T5 (T033, T194, T195).
  PowerPoint and the PDF of Desk Slides with its own choices come in S5
  (S194, S195). Each adds its tab to this dialog.
- The dialog has no help button (D-103).

## How it is checked

- AC-1 to AC-3: `tests/ui/exports.py`, the unit tests of
  `crates/desk-ui/src/export_dialog.rs`, and the comparison with
  `writer/87-export`.
- AC-4 to AC-6: the unit tests of `export_dialog.rs`, and
  `crates/desk-filters/tests/epub.rs` for what the book says.
- AC-7 and AC-9: the unit test of the print job in
  `crates/desk-ui/src/export.rs`, and `tests/ui/exports.py`, which also
  checks that the tab of the document shows.
- AC-8: seen on the screen.
- AC-10: `crates/desk-render/tests/tagged.rs`, which reads the elements
  back with Poppler, the unit test of the tab in `export_dialog.rs`, and
  `tests/ui/exports.py`.

## The pull requests

1. The Export dialog, with one path that writes the file (AC-1 to AC-6).
2. Print (AC-7 to AC-9).
3. The tagged PDF (AC-10).

## Assumptions

- The password has no hint, and the languages and the categories are those
  that Desk names, not those of Pages (D-099).
- What a tagged PDF has, in which order, and what is decoration (D-109, after the
  reading of Pages 16.0 on 22 December 2026).

## Questions for the maker

None.

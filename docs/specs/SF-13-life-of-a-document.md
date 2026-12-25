# SF-13 and SF-14: the life of a document in the three apps

Part 10 of [phase C1](../phases/C1.md). Desk Writer opens, saves and
keeps versions of its documents through the `Opener` of its profile.
Desk Tables and Desk Slides have none. Their documents live in the
window and are lost when it closes. Since part 9 their documents are
documents of `desk-model`, with a container of sheets or of slides
(B-166), so the same code can now save them.

## Goal

The three apps open, save and close their documents in the same way,
through the same code (rule 34, D-058). Each one saves in the format of
its kind of document: ODT, ODS or ODP of Desk's own (D-009). What
differs is in the profile: the formats, and the templates of the
chooser.

## What exists

- The shared window already does, for any app that gives an `Opener`:
  New, Open, the automatic saving, Save As, Duplicate, Rename, Move To,
  the versions, Revert, the recent files, the password, Close and the
  dialog of mockup `*/88-close`.
- `desk-odf` reads and writes a text document. It reads the cells of
  the sheets of an ODS file for the mail merge, and writes no ODS and
  no ODP.
- The chooser of templates is written for Desk Writer. Its two kinds of
  document are in the code.

## Acceptance criteria

### Files

- AC-1. A spreadsheet of Desk Tables is saved as ODS and opened again
  with nothing lost of what the model holds:
  - its sheets, in order, with their names;
  - each table, with its name, its place and size on the sheet, its
    header and footer rows and columns, its cells and their values,
    formulas and formats, and its style;
  - the charts, shapes, pictures and text boxes of each sheet, with
    their place and look;
  - the information of the document and its password.
- AC-2. Another program reads the ODS file as a spreadsheet. Each
  sheet is one `table:table`. Each table of Desk is a range of that
  grid, named by a `table:named-range` with its name. The ranges are
  one below the other, in the order of the tables, with an empty row
  between two of them. The charts and the other objects are in the
  `table:shapes` of the sheet. Where a table is on the sheet, and what
  only Desk has, goes in `desk:` attributes of its named range,
  written down in [odf-extensions.md](../odf-extensions.md) in the same
  change (D-009).
- AC-3. An ODS file of another program opens. Each sheet becomes a
  sheet. The cells it uses become one table at the top left of the
  sheet, as Numbers opens a spreadsheet of Excel. Its charts and
  shapes keep their place.
- AC-4. A presentation of Desk Slides is saved as ODP and opened again
  with nothing lost of what the model holds: its slides in order, each
  one's objects, presenter notes and whether it is skipped, the size of
  the slides, the information of the document and its password.
- AC-5. Another program reads the ODP file as a presentation: each
  slide is one `draw:page`, its objects are its frames and shapes, and
  its notes are its `presentation:notes`. An ODP file of another
  program opens with each page as a slide.
- AC-6. The writer and the reader of ODS and ODP are those of ODT. The
  styles, the objects, the tables, the charts, the pictures and the
  password are written once, whatever the body of the document. A
  test proves it: a table, a chart and a shape are written alike in the
  three formats.
- AC-7. A file is never left broken. The file is written beside the
  old one and then put in its place, as Desk Writer does today. A file
  that cannot be read gives the message of today and opens nothing.
- AC-8. The limits of the readers hold for the new bodies: the size of
  the file, the number of cells, of sheets and of slides. A file past
  one opens nothing and says why.

### The window

- AC-9. Desk Tables and Desk Slides give an `Opener` in their profile.
  With it, the shared window gives them what it gives Desk Writer:
  Open, the automatic saving, Save As, Duplicate, Rename, Move To, the
  versions, Revert, the recent files, the password, Close, and the
  dialog of mockup `*/88-close` when a new document that changed closes.
  One left as its template has it closes with no question. No code of
  `desk-ui` asks which app runs.
- AC-10. The Open dialog of each app has the filters of its formats.
  The recent files of an app are its own documents.
- AC-11. The table of the formats of Desk Writer is kept once:
  `desk-convert` and `desk-writer` read the same one. A template of
  text is written with the media type of a template (B-198).

### The chooser

- AC-12. When the app opens with no document, it shows the chooser of
  its mockup `*/80-chooser`. The title and the line under it name the
  formats of the app. Its templates come from the profile:
  - Desk Writer: those of today, word processing and page layout;
  - Desk Tables: Blank, in a section Basic. Table and Chart comes with
    the templates of phase T5 (B-253), as `changes.tsv` of the mockups
    says;
  - Desk Slides: the theme White, in a section Basic. Black, Gradient
    and the size of the slide come with the themes of phase S1 (B-252).
- AC-13. Save as Template and My Templates work in the three apps, with
  the template format of each: OTT, OTS and OTP.
- AC-14. The setting For New Documents of Settings, General has the
  name of the kind of document of the app: For New Spreadsheets in Desk
  Tables and For New Presentations in Desk Slides (B-153).
- AC-15. A file is open in one place: opening it again, by its name or by
  a link to it, shows the window it is in (D-108).
- AC-16. A file that another program changed after Desk read or wrote it
  is not saved over until the owner says so, and what the other program
  wrote is kept as a version first (D-108).
- AC-17. A read-only file is not saved over: Save asks for another one. A
  document opened by a link is saved in its file, and the link stays.

## Out of this part

- Opening Numbers and Keynote files. Desk Writer opens Pages files;
  the readers of the other two are rows of phases T and S.
- Export To, print and page setup: part 12.
- Password and lock in the Inspector, Reduce File Size, language and
  region, and the information of the document: part 11. AC-1 and AC-4
  keep what the model already holds of them.
- What the model does not hold yet stays out of the file: text in the
  cells and on the slides, and the comments, come with phase C3
  (B-169).

## How it is checked

- AC-1, AC-4 and AC-6: tests of `desk-filters` save a document and open
  it again, and compare the two models.
- AC-2, AC-3 and AC-5: test files written by hand in
  `crates/desk-filters/tests/data`, the shape of what LibreOffice
  writes. A reading of LibreOffice on the files of Desk is not part of
  the checks of CI; it is made once by hand and recorded.
- AC-7 and AC-8: the tests of today, run on the new formats, and the
  fuzzing of the readers.
- AC-15 to AC-17: tests of `desk-ui`, and `tests/ui/files.py` in Desk
  Writer and Desk Tables.
- AC-9 to AC-14: tests of `desk-ui`, and the UI tests of the three apps
  save, close and open a document.
- The chooser of each app is captured and compared with its mockup.

## The pull requests

1. The body of a spreadsheet in `desk-odf` and the ODS of
   `desk-filters` (AC-1 to AC-3, AC-6 to AC-8).
2. The body of a presentation and the ODP (AC-4 to AC-8).
3. The formats of the files kept once, for the three apps, and the
   `Opener` of Desk Slides (AC-9 to AC-11 for Desk Slides).
4. The `Opener` of Desk Tables, which reads and writes its document
   through the area of its window (AC-9 to AC-11 for Desk Tables).
5. The chooser and the templates of each app (AC-12 to AC-14).
6. Move To, in the three apps (AC-9).

## Assumptions

- A table of Desk is a named range of its sheet, as the table of
  [odf-extensions.md](../odf-extensions.md) already plans for several
  free tables on a sheet. The ranges are one below the other, so that
  two tables never share a cell of the grid, whatever their places on
  the canvas (D-095).

## Questions for the maker

None.

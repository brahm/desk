# SF-17 to SF-19: what a document keeps

Part 11 of [phase C1](../phases/C1.md). Besides its content, a document
has a password, a lock, information about itself, a language, and media
that can be made smaller. A file that opens with something missing says
so. Desk Writer has most of this, in code that the three apps can share.

## Goal

The three apps give a document the same commands for what it keeps, from
the same code (rule 34, D-058): Set Password, Lock Document, Document Info,
Language and Region, Reduce File Size and Document Warnings.

## What exists

- The files of the three apps keep the password, the lock, the
  information and the language (`crates/desk-filters/tests/kept.rs`).
- Set Password works in the three apps since part 10, which also fixed a
  crash of it in Desk Writer and Desk Slides.
- The lock, the language and the smaller media work on the text editor,
  which Desk Writer and Desk Slides have. Desk Tables has an area of its
  own.
- No app showed or changed the title, the author, the keywords and the
  comments of a document. Row W028 of Desk Writer was marked done with no
  test, and the history has no such field in `desk-ui`. The first pull
  request of this part builds it (L-007).

## Acceptance criteria

- AC-1. Set Password asks for a password, its confirmation and a hint,
  as `*/60-menu-main` lists it. The file opens again only with it, in
  each app (W026, T028, S028).
- AC-2. Lock Document keeps a document from edits, Undo and Redo until
  Unlock, in the three apps (W027, T029, S029). The banner of the lock
  shows over the document. The file keeps the lock. In Desk Tables, the
  commands that change the spreadsheet are off while it is locked.
- AC-3. Document Info shows the title, the author, the keywords and the
  comments of the document, and changes them as one step of Undo, in the
  three apps (W028, T030, S030, DOC-19, NDOC-13, KDOC-11). It shows the
  size, the place and the dates of the file below them when there is a
  file. The keywords are separated by commas. A locked document shows
  them without letting them change.
- AC-4. Language and Region works in Desk Slides as in Desk Writer
  (S033, PXV-09). That of Desk Tables comes with the cells that write
  numbers and dates, in C3 (T149).
- AC-5. Reduce File Size works in Desk Slides and in Desk Tables as in
  Desk Writer: it says when there is nothing to reduce, and otherwise
  reduces this file or a copy (W029, T031, S031, KXVI-06, NXVI-05).
- AC-6. Document Warnings lists in Desk Tables and in Desk Slides what a
  file of another program lost and the fonts it lacks, behind the banner
  of Desk Writer (T013, NINT-15, B-037).
- AC-7. The log of an opened ODT names each picture that Desk could not
  open, and why, and Document Warnings shows it (B-194).
- AC-8. The media of a document with a password are not written in the
  clear outside its file (B-187).

## How it is checked

- AC-1 to AC-6: the interface tests of the three apps, over the round
  trip of `crates/desk-filters/tests/kept.rs`.
- AC-7: a test of `desk-filters` with one picture of each kind.
- AC-8: a test that reads the folders of the cache and of temporary
  files while a movie is played and coded.

## The pull requests

1. The lock of Desk Tables, and Document Info in the three apps (AC-1 to
   AC-4).
2. Document Warnings in Desk Tables and Desk Slides, and what an ODT
   lost (AC-6, AC-7).
3. Reduce File Size in Desk Tables and Desk Slides, and the media of a
   document with a password (AC-5, AC-8).

## Assumptions

- The fields of AC-3 go in the dialog Document Info, which the three apps
  already have in Search Commands. iWork '09 has them in the Document
  inspector and iWork 16.0 has none. The approved picture of the Info
  tab (`writer/43-document-info`) draws the statistics alone, so the
  dialog leaves the picture as it was approved (D-096).
- Reduce File Size has the choices of iWork 16.0 in the rows of
  Libadwaita, as no approved picture draws it. The Mac was not connected
  to read what Low Quality makes of a movie, which is taken as 720p
  (D-098, B-258).
- A movie or a sound of any document stays in memory, and not only that
  of a document with a password (D-097).

## Questions for the maker

None.

# B-169: comments in the three apps

Part 3 of [phase C3](../phases/C3.md). Function SF-45 of
[`corpus/shared-functions.tsv`](../../corpus/shared-functions.tsv); rows
T092, T174, T175, S158, S159 and S160 of the inventory, and B-227.

## Goal

The comments, the highlights and the colors of the authors that Desk
Writer has work in Desk Tables and Desk Slides too, with one code. Numbers
and Keynote 16.0 have the same ones (NCEL-11, NXVI-29, NXVI-62, KSLD-14,
KXVI-12 to KXVI-14).

The references are the surveys of the three apps, the approved screens
`tables/52`, `slides/53`, `slides/66`, `slides/69` and `57` of the three
apps, and the pages Add and print comments of the guides of
[Numbers](https://support.apple.com/en-gb/guide/numbers/tan9cb3153b0/mac)
and [Keynote](https://support.apple.com/en-gb/guide/keynote/tan076c382d1/mac).

## Acceptance criteria

### On the text, the objects and the cells

- AC-1. A spreadsheet and a presentation hold comments on the text of a
  box or a shape, on an object and on a cell, with their replies. ODS and
  ODP keep them, and an edit of one is undone. A comment on a cell that
  another program wrote is read, and Document Warnings no longer counts it
  as left out.
- AC-2. Comment and Shift+Ctrl+K write on the cell, the object or the text
  selected, or on the word at the cursor, in a balloon
  beside it that closes once it is written. Highlight
  marks the text selected of a box or a shape. A cell takes no highlight
  (NXVI-62).
- AC-3. The marks are those of Desk Writer, in the color of the author:
  the text with a square beside its line, an object with a square at its
  corner, a cell with a triangle at its top right corner (NS-1188). A
  click on a mark opens its balloon. The triangle was yellow for every
  author and was printed with the table. It is now a mark of the window,
  as the others.
- AC-4. Next Comment and Previous Comment go through the sheets or the
  slides in their order, and show the one that has the comment.
- AC-5. The context menu of the objects of a slide has Add Comment, as
  `slides/66` draws it. Desk Writer and Desk Tables keep the menus of
  objects that were read in Pages and Numbers.
- AC-6. View > Author Color is in Desk Tables and Desk Slides, as their
  screens `57` draw it. Highlight, Next Comment, Previous Comment and
  Remove Highlights and Comments are in Search Commands of the two, as
  their Insert menus do not draw them.
- AC-7. The bar of comments and changes stays with the documents that can
  track changes, which are those of Desk Writer. Neither the approved
  screens nor the surveys of Numbers and Keynote have it.

### The page of the sidebar

- AC-8. The Comments page is one for the three apps. Its cards are under
  the name of their page, sheet or slide. A card quotes the text, the name
  of the object, or the name of the cell and what it shows, as `tables/52`
  draws the name of the cell.
- AC-9. The button beside Add Comment has the menu of the approved
  screens: Sort by Page, Sort by Sheet or Sort by Slide, Sort by Date, and
  under Show, All Authors and each author of the document. By date, the
  newest is the first, and the cards have no headings. The choices last
  while the window is open.
- AC-10. Show Comments, in Search Commands, is on at first. Off, the page
  shows no mark. A new comment turns it on again, and so does going to one.

### On the sheet or the slide itself

- AC-11. Comment with nothing selected on a sheet or a slide puts a
  comment on the sheet or the slide itself, as Numbers and Keynote do. Add
  Comment of the menu of a slide in the navigator does too (`slides/69`,
  B-227). The box is 240 by 140 points, in the middle of the slide or of
  what is in sight of the sheet (reading of 2026-12-24).
- AC-12. Such a comment is a box that is always open, over the objects. It
  is moved and resized with the pointer, its text is written in it, and it
  takes no replies. Its Delete button shows while the pointer is over it. A
  copy of its sheet or slide has a copy of it.
- AC-13. ODP keeps it as the annotation of the page, which LibreOffice
  shows. ODS has no place for one on a sheet, so it goes in an extension
  written in [odf-extensions.md](../odf-extensions.md).

## Left to other phases

- The cards of the tracked changes in the Comments page: B-129, phase W7.
- Print and PDF with the comments of slides: S166 and S167, phase S5.

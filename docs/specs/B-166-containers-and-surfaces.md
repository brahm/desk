# B-166, B-167: the containers of sheets and of slides, and the surface

Part 9 of [phase C1](../phases/C1.md). It changes what a document is in
`desk-model`, and how Desk Tables edits one. It draws no new screen: the
window of each app shows what it shows today.

## Goal

A document of Desk Tables and one of Desk Slides are documents of
`desk-model`, as one of Desk Writer is. Then the file commands, the
versions, the canvas and the editors serve the three apps with the same
code (D-058, D-059), and every edit of Desk Tables is an operation with
an inverse, as rule 26 asks.

Today `Container` has pages alone. A presentation is a page layout
document with a list of slides beside its container. A `Workbook` is not
a `Document`: the window of Desk Tables keeps it, and undoes with whole
copies of it, 100 at most.

## Acceptance criteria

The containers:

- AC-1. A `Document` holds one of three containers: pages, sheets or
  slides. `Document::new_spreadsheet` and `Document::new_presentation`
  make the last two. The metadata, the styles, the object styles, the
  table styles, the text settings and the lock are the same in the
  three.
- AC-2. The container of sheets has one sheet at least. A sheet has a
  stable id, a name that no other sheet has, whatever the case, and its
  objects. The order in which the sidebar lists the objects of a sheet
  is kept apart from where they are on it (NTAB-03).
- AC-3. A table on a sheet is the table object of Desk Writer, and a
  chart is its chart object. A new spreadsheet has one table of 7 columns
  and 22 rows, with its name showing, and a new sheet one of 5 columns and 10
  rows, as in Numbers 16.0 (B-274). Each has one header row and one header
  column, columns of 98 points and rows of 20.
- AC-4. The container of slides has the size of the slide, 1024 by 768
  points in a new presentation, and one slide at least. A slide has a
  stable id, its objects, its presenter notes and whether it is skipped.
- AC-5. `Document` has no list of slides beside its container, and
  `Op::SetSlides` is gone. The tests of presentations of today (KAPR-04,
  KSLD-06, KSLD-15, KINT-08) pass on the container of slides.
- AC-6. A document of pages is the one of today. The tests of
  `desk-model`, `desk-layout`, `desk-render`, `desk-filters` and Desk
  Writer pass with no change to them.

The surface:

- AC-7. A surface is a page, a sheet or a slide. The model gives, for
  a surface, its kind, its size and its objects from back to front. A
  page has the size of the page setup and a slide the size of the
  presentation. A sheet has no size: it gives the room that its objects
  take from its top left corner.
- AC-8. Inserting, removing and replacing an object are the same
  operations on the three kinds of surface, each with its inverse.
- AC-9. An object stays on its sheet or its slide when that one moves
  in the list. It goes when the sheet or the slide is deleted, and
  comes back with Undo. A copy of a sheet or of a slide has copies of
  its objects, with ids of their own.
- AC-10. An object copied from a page and pasted on a sheet or on a
  slide is the same object, apart from its id and from what it is
  anchored to. The same holds in the other directions.
- AC-11. `desk-ui` reads the slides, the sheets and the kind of surface
  from the container. The slide navigator, the notes, Skip Slide and
  the outline of Desk Slides behave as today, and their UI tests pass
  with no change.

The edits of Desk Tables:

- AC-12. The window of Desk Tables holds an `Editor` on a document of
  sheets. `Workbook`, its copies for Undo and the limit of 100 steps are
  gone, and the tests of `workbook.rs` pass on the container of sheets.
- AC-13. Each edit of today is one action of the `Editor`: Add Sheet,
  Duplicate Sheet, Delete Sheet, Rename Sheet, Move Sheet, Insert
  Table, Change Table, Rename Table, Show Table Name, Move and Delete.
  A test applies each one and then its inverse, and the document is
  equal to the one before.
- AC-14. Undo and Redo of Desk Tables are those of the `Editor`. The
  menu names the action, as "Undo Rename Sheet". Undo shows the sheet
  and the selection of before the action, as today.
- AC-15. An action of the history holds what changed, not a copy of
  the document: renaming a sheet is one operation with the id of the
  sheet and its name.
- AC-16. An edit that is refused changes nothing and enters no
  history: a name with spaces alone, a name that is taken, and the
  deletion of the only sheet. The message is the one of today.
- AC-17. An operation that names a sheet, a slide or an object that
  does not exist returns a `ModelError`. It never panics and never
  changes the document.

## Out of this item

- The files. Saving and opening ODS and ODP of Desk's own, the
  versions, the chooser and the recent files in Desk Tables and Desk
  Slides are part 10 of C1 (SF-13, SF-14).
- The canvas. One canvas that draws and edits the objects of a page, a
  sheet and a slide is phase C2 (B-170). Until then the canvas of Desk
  Tables draws the outline of each table, as today, and Desk Slides
  draws a slide as a page.
- Text and comments in a cell, on a sheet and on a slide are phase C3
  (B-169).
- A table as large as a sheet needs, and its edits cell by cell, are
  phase C4 (B-054, B-056). In C1 the tables of a sheet are whole
  objects.
- The tabs and the pane of the sheets are phase T1. Slide layouts and
  themes are phase S1 (D-071).

## How it is checked

- AC-1 to AC-10 and AC-15 to AC-17: unit tests of `desk-model`, each
  citing its criterion. For AC-8, AC-9 and AC-13 a property test
  applies a random run of operations and then their inverses in
  reverse, on each container, and compares the documents.
- AC-5, AC-6, AC-11 and AC-12: the tests of today, run with no change
  besides how a test builds its document.
- AC-13, AC-14 and AC-16: the UI tests of Desk Tables of today for
  each edit, with Undo and Redo after it.
- The check of the layers (`scripts/project-checks.sh`) shows that no
  change to a document is made outside `desk-model`.

## Assumptions

None that needs a decision. The containers and the surface are those
of D-059, and the edits as operations are rule 26.

## Questions for the maker

None.

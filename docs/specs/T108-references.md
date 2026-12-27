<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# What a formula refers to

The first piece of part 8 of [phase C4](../phases/C4.md): how a formula names
cells, in its table and in the others, and what happens to it when they move.
The editor that writes these names comes in the next pieces. References: "Refer
to cells in formulas" of the guide of formulas and functions, the rows NFOR-09
to NFOR-12 and IOP-14 of the matrix of iWork '09, and ODF 1.3, part 4. Rows of
the inventory: T108; of the backlog, B-015, B-106 and B-336.

## Acceptance criteria

### In its own table

- AC-1. `C` is every cell of column C and `B:C` those of two columns; `1:1` is
  every cell of row 1 and `2:6` those of five rows. `$C`, `$B:$C` and `$2:$6`
  stay when the formula is copied, and the others move along.
- AC-2. These cells are those of the body, without headers and footers, as those
  that a header names. A total in the footer adds its column and not itself.
- AC-3. The text of a header names its column or its row, with quotes or
  without: `SUM('Net price')` and `SUM(Net price)` are one formula, which shows
  quotes only when the text would read as something else. A header
  merged over several columns names all of them. With several header rows, the
  one nearest to the body is looked at first.
- AC-4. The text of a column header and that of a row header, with a space
  between them, name the cell where they cross, in any order: `2006 Revenue`.
- AC-5. A word that is a header and also the letters of a column, as `Abr`, is
  the header.

### In another table

- AC-6. `Table 2::B5` is a cell of another table, and `Sheet 2::Table 2::B5` one
  of a table of another sheet. A range, whole rows and columns, headers and
  crossings go after the two colons too. A name with other signs than letters,
  digits, spaces, `_` and `.` goes between single quotes.
- AC-7. A table with no sheet before it is looked for on the sheet of the
  formula and then on the others. A header that the table of the formula has not
  is looked for in the others, and names a table when only one has it.
- AC-8. A formula typed keeps the names of the table and of its sheet in full:
  with the table when it is another one, and with the sheet when it is another
  sheet. A header typed is kept as the cells that it names, so that a copy of
  the formula reads other cells, and the editor shows its name again
  (T103-formula-editor AC-13). The names of headers that a file has stay as they
  are.
- AC-9. A formula computes with what the cells of the other table show now, their
  formulas too, across any number of tables. Two tables may read each other. A
  cell that depends on itself through another table shows the error of a cycle.
- AC-10. A table that does not exist gives `#REF!`, and the formula keeps the
  name, so that it computes again when the table comes back with Undo.
- AC-11. OFFSET, INDIRECT, COLUMN, ROW, FORMULATEXT, REFERENCE.NAME, ADDRESS and
  the functions that look values up take cells of other tables. REFERENCE.NAME
  gives the table and the sheet when it is asked for them (B-336).
- AC-12. It is so on a page, on a sheet and on a slide.

### When things move

- AC-13. Rows and columns added, deleted or moved in a table change the formulas
  of the other tables that read it, in the same step of Undo. So do cells
  dragged to other cells of their table, and there the formulas of that table
  too: a cell is followed, and a range when all of it moves (NFOR-12). Cells
  moved to another table keep reading the cells that they read, and what reads
  them names the table where they are.
- AC-14. A new name of a table, of a sheet or of a header changes the formulas
  that use it, in the same step.
- AC-15. A copy of a table reads what the first one reads. A copy of a sheet
  reads its own tables.

### In files

- AC-16. ODF has the cells that a formula reads, so that LibreOffice computes
  the same: whole columns and headers go as their cells, and other tables as
  cells of their sheet. Desk keeps the formula as it was typed beside them, and
  reads it back.
- AC-17. A formula of an ODS file of another program that reads another sheet
  opens as a reference to the table of that sheet.

## Decided on the record

D-232 has what no guide says.

## Not here

- The menus of a token and the choice of cells with the mouse came with the
  formula editor (T103-formula-editor).
- The rules of cells that compare with a cell of another table are AC-32 of
  B-122-look-of-tables.
- The formulas of files of Pages that read another table are B-106 (X1).

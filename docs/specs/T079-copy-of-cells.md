<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Copy, paste and move of cells

The first piece of part 9 of [phase C4](../phases/C4.md). References: "Copy,
move, or delete cell content" of the guide of Numbers, the rows NCEL-10,
NFOR-13, NTAB-17 and NEST-04 of the matrix of iWork '09 with IOP-19 of that of
Pages, the readings of the Paste commands in the survey of Numbers (NS-0045,
NS-0046, NS-0296), and the approved mockup `tables/66-menu-cell`. Rows of the
inventory: T079 and T080.

## Acceptance criteria

### Copy and Paste

- AC-1. Copy with cells selected keeps their content, formulas, data format,
  rules, fill, lines, comment, link and the objects in their lines. The other
  programs get lines of values between tabs, as before.
- AC-2. Paste puts the cells from the first one selected on, over what was there,
  in any table of the app. The table gets rows and columns where they need them.
- AC-3. One cell copied goes in every cell selected, in several places too. Cells
  copied in several places keep the distance between them, and the cells between
  them stay as they were. Several cells copied over an area of several fill it and
  no more: they repeat in it, and what is left over is cut. 2 by 2 cells with 1, 2,
  3 and 4 give 1 2 1, 3 4 3 and 1 2 1 in 3 by 3 (NS-0044).
- AC-4. The references of a pasted formula move as far as the formula did, but not
  those with a $. A name of another table stays.
- AC-5. Merged cells come merged, and those they land on part.
- AC-6. Paste and Match Style brings the content and its data format. The fill, the
  lines and the letters are those of the cells pasted over.
- AC-7. Paste Formula Results brings what the formulas gave in place of them, with
  the look of the cells. It is on when a formula was copied.
- AC-8. With no cell selected, the cells make a table of their own, in the look of
  the table they are from. While a text is typed, it takes what the cells show.
- AC-10. A table copied alone goes into the selected cells as its cells do.
- AC-11. A pasted comment and a pasted object are copies: a change of one does not
  reach the other.
- AC-12. A drag of cells with Alt copies them in the same way.

### Rows and columns copied

- AC-9. Insert Copied Rows adds rows above the first cell selected, and Insert
  Copied Columns adds columns before it. The cells copied go there. References
  kept with a $ follow the rows and columns added.

### Move

- AC-13. Cut leaves the cells with no content and no comment. Their look stays.
- AC-14. Mark for Move outlines the selected cells. Move Marked Cells then takes
  them to the selected cell, in this table or in another, as a drag does:
  formulas keep reading the same cells, and those that read a moved cell follow
  it. A mark goes away when its table changes.
- AC-15. A moved cell takes along its fill, its lines, its format and its comment.

### Delete and Clear

- AC-16. Delete empties the selected cells, takes their comment away and leaves
  their format and their look. Clear, in the menu of cells, leaves them as new
  cells.

## Decided on the record

D-237 has what no guide says, and D-285 what Numbers 16.0 showed on 27 December.

## Not here

- The copy of cells between the three apps that keeps formulas and styles, and
  cells as HTML, stay in X1 (B-014).
- An object pasted in a cell as its picture (T082), and the keys of the cells
  (T074, T076), come in the next pieces of part 9.

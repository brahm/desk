<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Text to table and table to text

The fifth piece of part 9 of [phase C4](../phases/C4.md). Reference: TAB-05 of the
matrix of Pages '09, whose commands the current Pages does not have (D-002). Row of
the inventory: W129. It closes B-264.

## Acceptance criteria

### Convert Text to Table

- AC-1. The paragraphs that the selection of the body goes over become a table in
  their place, in the line. Each paragraph is a row and each tab starts a column.
- AC-2. A text that reads as a number, a date or a formula makes its cell one, as
  when it is typed there.
- AC-3. Letters keep what is set over their paragraph style, such as bold, a color
  or a link. The rest of the look is that of new tables, with no headers.
- AC-4. A picture, a shape or an equation in the line goes along to its cell.
- AC-5. A text with a note, a table, a movie or a group stays as it is, and the
  app rings the bell: no cell holds them. So does a text or a table of more than
  1,048,576 cells.

### Convert Table to Text

- AC-6. Each row becomes a paragraph, with a tab between the cells. Formulas leave
  their results, and numbers and dates what they show.
- AC-7. Letters keep what is set over those of the table, and a cell that links
  leaves a link.
- AC-9. A table in the line leaves its text there. The text of one that moves with
  the text goes after the paragraph it follows. One that stays on its page
  becomes a text box in its place.

### Both

- AC-8. With Track Changes on, the text converted is a deletion and the new text an
  insertion.
- AC-10. Each command is one step to undo. Convert Table to Text is in the menu of
  the table, as `tables/519-menu-table` draws it, and both are in Search Commands.
  Text to Table is on while text of the body is selected, Table to Text with a
  table that is not locked, both in Desk Writer alone.

## Decided on the record

D-241 has what no guide says.

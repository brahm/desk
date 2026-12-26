<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The formula editor

The second piece of part 8 of [phase C4](../phases/C4.md): how a formula is
typed and changed over its cell. What its names refer to is in
[T108-references.md](T108-references.md). References: the mockups `tables/520`
and `tables/524` (D-205), "Add and edit formulas" of the guide of formulas and
functions, the rows NFOR-01, NFOR-05, NFOR-06 and NFOR-10 to NFOR-12 of the
matrix of iWork '09, and the rows NS-0728 to NS-0737, NS-1630 to NS-1636 and
NS-1663 to NS-1669 of the survey of Numbers. Rows of the inventory: T103, T108
and T114.

## Acceptance criteria

### The editor

- AC-1. With a cell selected, `=` opens the editor over the cell, with nothing
  after the sign (NS-0728, NS-1632). A double click and F2 open it with the
  formula of the cell (NS-1633). A number with a format opens as it is stored,
  in the text of the cell.
- AC-2. The editor has a handle that drags it, the button Σ, the formula, Cancel
  and Accept, as `tables/520` draws them. It starts at the left edge of the
  cell, stays inside what is in sight, and takes more lines when the formula is
  long.
- AC-3. Return and Tab save the formula and go to the next cell, as in the text
  of a cell. Accept and a click outside the tables save it. Escape and Cancel
  leave the cell as it was (NS-1635, NS-1636).
- AC-4. The menu of Σ has Show Formula as Text, which shows no tokens, and
  Convert Formula to Text in Cell, which leaves in the cell the text of the
  formula as text, without the `=` (NS-0730).
- AC-5. Edit Cell as Formula opens the editor with what the cell has after the
  sign `=`. While the editor is open, the same command converts the formula to
  text (NS-0737, NS-1630, NS-1631). It is a command of Desk Tables, for one cell
  (NS-0055, NS-0296).
- AC-6. In Desk Tables the formula bar has the same formula as text, and changes
  with it. A formula is typed there too, and any other content of a cell. Cancel
  and Accept stand after it while something is edited (NFOR-06). The name of the
  cell at its start opens a menu, with Go to Cell and the tables of the sheet.

### Tokens

- AC-7. A function with its parenthesis and a reference that names cells are
  tokens, each with an arrow. A reference has a color, and its cells have the
  same color in their table, also when it is another table in sight. One
  reference written twice has one color. The cells keep the colors while the
  cell of the formula is selected (PS-2599).
- AC-8. What is being typed becomes a token when the cursor leaves it. The
  cursor passes a token in one step, and Backspace takes it whole.
- AC-9. The arrow of a reference opens the menu of `tables/524`: Preserve Row and
  Preserve Column for the start and for the end, and for a cell only once. An
  item that a reference has not, as the row of a whole column, is off.
- AC-10. The arrow of a function opens its help: what it does, and its
  arguments.

### Cells chosen with the mouse and the keyboard

- AC-11. While the editor is open, a click on a cell of any table puts its
  reference at the cursor, and a drag puts a range. A letter or a number of the
  bars puts a whole column or row. With a reference selected, the new one takes
  its place.
- AC-12. Without an operator before it, a reference that is put gets a `+`, and
  inside the parentheses of a function a comma, or a semicolon where the comma
  is the decimal separator (PS-2597). Two dots at the corners of its cells make
  the range larger or smaller, and keep what it preserves (PS-2595).
- AC-13. A cell under a header and beside another goes by its headers, as
  `2006 Revenue`, while Use Header Names as Labels is on in the Preferences
  (NS-0644). It goes by its letters and its number when the names are not enough
  to find it. The formula keeps the cells and not the names, those that are
  typed too, so that it reads other cells when it is copied to them. The name of
  the table goes with the headers only when they do not say which it is.
- AC-14. Alt with an arrow does it from the keyboard, from the cell of the
  formula on; with Shift it changes the range. Alt with Home, End, Page Up and
  Page Down goes to the first and to the last cell of the row and of the column
  that are no headers. Ctrl+Alt+Page Up and Page Down go to another table.
- AC-15. Ctrl+K goes through the four ways to preserve the row and the column of
  the selected reference, and with Shift back. Alt+K goes through those of the
  start and of the end of a range, one after the other, and with Shift back.
- AC-16. Alt+Return puts a line break and Ctrl+Tab a tab, which change nothing in
  the result.

### On every surface

- AC-17. All of this is so on a page, on a sheet and on a slide.
- AC-18. Save, Print, Export and what else takes the document put the formula in
  its cell first.

## Decided on the record

D-233 has what no guide says.

## Not here

- The result at the foot of the window, the messages of errors and the
  calculator are the next piece of part 8, and so are the browser of functions
  in the place of the Inspector, the quick formulas and the names of functions
  in the language of the interface.

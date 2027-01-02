<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Errors, warnings and results of formulas

The third piece of part 8 of [phase C4](../phases/C4.md): what a formula says
when it has no result, and its result while it is typed. The editor is in
[T103-formula-editor.md](T103-formula-editor.md). References: "Review formula
errors and follow best practices" and "Refer to cells in formulas" of the guide
of formulas and functions, the row NFOR-08 of the matrix of iWork '09, the rows
NS-0620, NS-0733, NS-0734 and NS-1300 of the survey of Numbers, and the reading
of Numbers 16.0 of 25 December 2026 (B-338). Rows of the inventory: T109, T114
and T103.

## Acceptance criteria

### Errors

- AC-1. A cell whose formula has an error shows a red triangle in its middle, in
  place of the code of the error. The same goes for each cell that an array
  leaves with no value.
- AC-2. A click on the triangle selects the cell and opens its message beside
  it. Show Formula Message does the same from the keyboard, and is off for a cell
  that has none.
- AC-3. The message says why, by the part of the formula that fails first: the
  function or the operator, a name that nothing has, a division by zero, a number
  that is too large or that the function does not take, a value that was not
  found, or a cell with an error of its own, by its name, which a click goes to.
- AC-4. An array with no room says which cells must be empty, or how many rows
  and columns the table needs (B-338).
- AC-5. A cell of a cycle says that its formula reads its own cell. One outside
  the cycle that reads a cell of it names that cell.
- AC-6. The screen reader says the message with the cell. In a PDF the triangle
  has the code as its description.
- AC-7. A copy as text and every file keep the code, `#DIV/0!` and the like.

### Warnings

- AC-8. A cell whose formula adds a duration and a number shows its result and a
  blue triangle at its upper left corner. The message says that the units of the
  duration were left out (B-338). A comparison does not count.

### The result while a formula is typed

- AC-9. While a formula is edited, the bar at the foot of Desk Tables shows
  Formula Result and the result, in the format of the cell. With a formula that
  cannot be read it says that it has a syntax error, and for another error it has
  the message (NS-0620, NS-0733).
- AC-10. With a reference selected in the editor the bar shows its values
  instead, as `{80;45;95}` (NS-0734): a comma goes between columns and a semicolon
  between rows. A long list is cut.
- AC-11. A formula of numbers alone has its result there too, so that the editor
  is a calculator: `=12*3` shows 36, and Escape leaves the cell as it was (T114,
  NS-1300).

### Cells that an array fills

- AC-12. For a cell that the formula of another one fills, the formula bar shows
  the name of that cell, which a click selects, and its formula. What is typed
  goes in the cell itself (B-338).

### On every surface

- AC-13. The triangles and the messages are on a page, a sheet and a slide.

## Decided on the record

D-234 has what no guide says.

## Not here

- The warning of a formula that reads an empty cell, which only iWork '09 has
  (T110), comes in T2.
- The names of functions in the language of the interface are in
  [T106-functions-in-the-language](T106-functions-in-the-language.md).

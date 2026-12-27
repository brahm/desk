<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The functions beside the formula editor

The fifth piece of part 8 of [phase C4](../phases/C4.md). References: "Calculate
values using data in table cells" of the guide of Numbers, the row NFOR-07 of the
matrix of iWork '09, the groups Functions sidebar of the survey of Numbers and
Functions pane of the survey of Pages, and the approved mockup
`tables/520-formula-editor`. Rows of the inventory: T010, T103, T104, T115,
S126 and W133. Row of the backlog: B-035.

## Acceptance criteria

### The pane

- AC-1. While a formula is edited, the Inspector shows Functions in place of its
  tabs, in the three apps. The tabs come back when the editor closes. An
  Inspector that is hidden stays hidden.
- AC-2. The pane has a search, a column of categories and one of functions, in
  alphabetical order. The categories are All, Recent, Date and Time, Duration,
  Engineering, Financial, Logical and Information, Numeric, Reference,
  Statistical, Text and Trigonometric.
- AC-3. Recent has the last ten functions put in a formula from the pane or from
  the suggestions, the newest first. They stay for the next time.
- AC-4. The search goes over the names and what the functions give, in every
  category. A function whose name starts with the text comes first.
- AC-5. Under the columns is the help of the function chosen: its name, what it
  gives, how it is written, what each argument is and which may be left out, and
  notes when it has some, and an example with what it gives. The function of
  the formula where the cursor is, or the one suggested, is chosen by itself.
- AC-6. Two buttons go back and forward in the functions looked at.
- AC-7. Insert Function, a double click on a function and Return on it put the
  function at the cursor of the formula, with its arguments.
- AC-8. Function Browser, with Ctrl+Shift+F3, shows the pane with the keyboard in
  its search. With no formula being edited it starts one in the selected cell.

### The arguments

- AC-9. The arguments of a function put in a formula are places to fill, and the
  first one is selected. Those that may be left out show paler.
- AC-10. What is typed, a cell that is clicked and one chosen with the keyboard
  take the place of the argument that is selected.
- AC-11. The arrow of an argument that takes one of a few values lists them, and
  its tooltip says what the argument is.
- AC-12. A comma typed right before another argument selects that one in place of
  a second comma. So does a semicolon.
- AC-13. The arguments left to fill are not in the formula of the cell, nor in
  its result while it is typed. Those that may be left out go with the comma
  before them. There is no result before the others are filled.

### The suggestions

- AC-14. With two letters or more of a name typed, a strip under the editor has the
  functions that start with them, five at most, and the first one is marked.
  The rest of its name shows in grey after the cursor.
- AC-15. The Down and Up keys mark another one. Tab and a click put the one marked
  in the formula, with its arguments, and Escape hides the strip.

## Decided on the record

D-236 has what no guide says.

## Not here

- The names of the functions and their help in other languages are in
  [T106-functions-in-the-language](T106-functions-in-the-language.md).

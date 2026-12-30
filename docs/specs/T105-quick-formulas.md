<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Quick formulas and instant calculations

The fourth piece of part 8 of [phase C4](../phases/C4.md). References: "Quickly
calculate a sum, average, and more" and "Calculate values using data in table
cells" of the guide of Numbers, the rows NFOR-03, NFOR-04 and NINT-13 of the
matrix of iWork '09, the groups Instant calculations and Quick formulas of the
survey of Numbers, and the approved mockups `tables/01-window`,
`tables/67-menu-formula`, `tables/90-narrow-640` and
`tables/521-menu-calculations`. Rows of the inventory: T004, T008 and T105. Rows
of the backlog: B-031, B-137, B-236 and B-273.

## Acceptance criteria

### Quick formulas

- AC-1. The Insert Formula button of the header bar of Desk Tables, and Formula in
  the Insert menu of the three apps, have Sum, Average, Minimum, Maximum, Count,
  Product and New Formula. The first six are on with cells of one table
  selected, all together. New Formula is on with one cell and opens the editor
  in it.
- AC-2. With cells of one or more columns selected, the formula of each column
  goes in the first row under them where all those places are empty. With no such
  row, a new one is added after the body.
- AC-3. With cells of one row selected, the formula goes in the first empty cell
  after them, or in a new column at the end.
- AC-4. With whole columns selected, the formulas read the whole column and go in
  the footer. A table with no footer gets one, and so does one whose footer is
  taken.
- AC-5. With whole rows selected, the formulas go in a new column at the end.
- AC-6. With one empty cell selected, the formula goes in it and reads the filled
  cells right above, or those right before it when there are none above. With
  neither, the editor opens with the function in it.
- AC-7. Header cells in the selection stay out of the formulas when others are
  selected with them. The cells of the results are selected at the end, and all of
  it is one step of Undo.

### Instant calculations

- AC-8. With two cells or more selected, the bar at the foot of Desk Tables shows
  a chip for each function chosen, with its name and its result: SUM, AVERAGE,
  MIN, MAX and COUNTA at the start (NS-0616). The cells may be in several places. A
  function that cannot compute them has no chip.
- AC-9. The button after the chips opens a menu with the 17 functions of mockup 521,
  each with a check mark while it shows (NS-0618). The choice stays for the next
  documents.
- AC-10. A chip dragged to a cell of any table in sight writes its formula there
  (NS-0617).
- AC-11. The chips and their menu are not in a window narrower than 720 px
  (B-273).

### The bars

- AC-12. The formula bar and the bar at the foot go across the whole width of the
  window beside the sidebar, over and under the Inspector too (B-273).

## Decided on the record

D-235 has what no guide says.

## Not here

- With one cell selected, the kind and the real value of its content (NS-0378,
  NS-0619, T094) come in T2.

<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The look of tables

Part 7 of [phase C4](../phases/C4.md): the rules that highlight cells, in the
three apps. References: the surveys of the corpus read on the Mac (NS-0397 to
NS-0413, NS-1291, PS-1442 to PS-1453, KS-0402, KS-0966), the guide of Numbers
for Mac ("Use cell conditions"), the matrices of iWork '09 (NCEL-06, TAB-21,
KTAB-08, NXVI-26), and the mockups [tables/508 and 512](../mockups/README.md)
(D-205). Rows of the inventory: T090 and the rules of S127; of the backlog,
B-122.

## Acceptance criteria

### The rules of cells

- AC-1. The Cell tab lists the rules of the selected cells in their order. The
  row of a rule has its name, its value, the color or the letters of its look, a
  button that deletes it and a handle. Add Rule opens Choose a Rule, with the
  tabs Number, Text, Date, Duration and Cell of mockup 512.
- AC-2. A rule opens to Test, its values and Style. Test has the tests of the
  same tab. A value takes effect as it is typed, and all that is typed in one
  field is one step of Undo. A text that is no value of the rule leaves it as it
  was and marks the field. A rule with no value yet never holds.
- AC-3. The tests are those of iWork. Number and Duration have the six
  comparisons, between and not between, and Number has positive and negative too.
  Text has is, starts with, ends with and contains, each with its opposite. Cell
  has blank, checked and TRUE, each with its opposite. A rule looks at the values
  of its tab alone.
- AC-4. Date has yesterday, today and tomorrow; in this week, month or year; in
  the next and in the last so many days, weeks, months or years; exactly, before,
  after and between a time counted from today, ago or from now; and the date,
  before the date, after the date and in the range, with typed dates. Weeks start
  as in the region of the document.
- AC-5. Style has the six looks of letters and the six fills of iWork, and Custom
  Style, which shows bold, italic, underline and strikethrough, the color of the
  text and that of the fill.
- AC-6. The first rule that holds and sets an attribute wins. A drag of the
  handle, or Alt with Up and Down, moves a rule.
- AC-7. The button of a value takes the cell that is clicked next, and shows its
  address, which can be typed too. In several cells the address moves along with
  each cell, but not the row or the column with $. It follows the rows and
  columns that are added and deleted.
- AC-8. Selected cells with different rules show Combine Rules, which gives all
  of them the rules of each. Add Rule adds one to those that each has.
- AC-9. The menu of Add Rule has Select Cells with Matching Rules, which selects
  the cells of the table with the rules of the selected one, and Clear All Rules.
- AC-10. Conditional Highlighting… in Search Commands, and Show Highlighting
  Rules… in the menu of cells of Desk Tables, open the Cell tab at the rules.
  They are on with cells or with a whole table selected, whose rules are then
  those of all its cells.
- AC-11. All of it works in a table of a page, of a sheet and of a slide, and
  each change is one step of Undo.
- AC-12. A file in ODS has the rules as the conditions of ODF, so that
  LibreOffice shows the same look where ODF has the test, and the conditions of a
  file of LibreOffice open as rules. What ODF has no place for stays in the
  extension of the table. The cells of a file of another program take at most
  1,048,576 rules that name cells, so that a short file cannot fill the memory.

## Decided on the record

D-226 has what no reading, guide or standard says.

## Not here

- Cells of other tables, and cells named by their headers, come with the formulas
  of part 8 (T108).

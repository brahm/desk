<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The look of tables

Part 7 of [phase C4](../phases/C4.md): the rules that highlight cells, the
lines, the colors of the rows and the size of the text of a table, the fill of
its cells, and the table styles, in the three apps. References for the rules: the surveys of the corpus read on the Mac (NS-0397 to
NS-0413, NS-1291, PS-1442 to PS-1453, KS-0402, KS-0966), the guide of Numbers
for Mac ("Use cell conditions"), the matrices of iWork '09 (NCEL-06, TAB-21,
KTAB-08, NXVI-26), and the mockups [tables/508 and 512](../mockups/README.md)
(D-205). References for the lines: the surveys NS-0347 to NS-0351, NS-0394 to
NS-0396, NS-1653 to NS-1656, PS-0515 to PS-0519, PS-0532 to PS-0534 and KS-0392 to
KS-0401, the rows NXVI-15 to NXVI-21, NCEL-09 and NTAB-13 of the matrix, and the
mockups of the Table and the Cell tab and tables/511. References for the fills:
NS-0393, PS-0531, KS-0400, and the rows TAB-22, NTAB-10, NCEL-07 and KTAB-06 of the
matrices. References for the styles: NS-0342, NS-1182 to NS-1184, NS-1277,
NS-1689 to NS-1693, NS-1728, KS-0388, KS-0962 and PS-0510, the rows NEST-01 to
NEST-06, NINT-12, PXV-14 and KMES-16 of the matrices, and the mockups of the
Table tab, tables/51 and tables/513. Rows of the inventory: T007, T065, T066,
T067, T068, T090 and S127; of the backlog, B-032, B-122 and B-297.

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

### The lines, the colors of the rows and the size of the text

- AC-13. The look of a table has its lines: the outline, those between the headers
  or the footer and the body, the horizontal and the vertical ones of the body, and
  those between the cells of the header rows, of the header columns and of the
  footer rows. A cell shows them, or a border of its own in their
  place. Added rows and columns, other headers and another table style leave the
  cells the borders of their own.
- AC-14. Appearance, in the Table tab, sets the font size, the outline with its
  style, color and width, the outline of the title, the five kinds of gridlines
  and the color of every other row. The outline is none, solid, dashed or dotted,
  and takes the place of the borders that cells had there. A gridline that is
  turned off comes back as it was. The text with a size of its own grows or
  shrinks as much as the other.
- AC-15. Sides, in the group Border of the Cell tab, has the nine buttons of
  iWork: all, inside, outside, left, vertical inside, right, top, horizontal inside
  and bottom. One of them is pressed. Those inside are off with one cell. In a
  table with the columns from the right, left and right are as they are seen.
- AC-16. Border Style, Border Color and Border Width change the borders that the
  pressed button chooses, and nothing else. They say Different Values where these
  borders differ. The color and the width are not there with No Border.
- AC-17. Border Styles, the button beside Border Style, has the four borders used
  last, those of the look of the table, Default Style, which takes away what the
  cells have of their own, and No Border.
- AC-18. Alt+Shift and an arrow, and four commands in Search Commands, take away
  the border on that side when all the selected cells show it, and else draw it
  as the one used last.
- AC-19. The lines stay in a file of ODF. In a file that has the lines of each cell
  alone, of another program or of an older Desk, the look takes the line that most
  cells of each part have, and the other cells have theirs.
- AC-20. All of it works in a table of a page, of a sheet and of a slide, and
  each change is one step of Undo.

### The fill of the cells

- AC-21. Fill, in the Cell tab, has the kinds of iWork: No Fill, Color, Gradient,
  Advanced Gradient, Image and Tinted Image, with the rows of the fill of an
  object. It changes the selected cells, or all of them with the whole table
  selected. No Fill leaves nothing in a cell that the look of the table fills.
  Cells whose fills differ show Different Values: in the color when all have
  one, and else in the kind.
- AC-22. A gradient goes across its cell or its merged cells, and a picture is sized as in
  an object and cut at the borders of the cell. The text stands over both, and the
  fill of a rule over the fill of the cell.
- AC-23. The fills stay in a file of ODF. Other programs show the picture, and the
  first color of a gradient. The fills of cells in the files of Pages, Numbers and
  Keynote open with their gradients and pictures.
- AC-24. All of it works in a table of a page, of a sheet and of a slide, and
  each change is one step of Undo.

### The table styles

- AC-25. Table Styles, at the top of the Table tab, has the name of the style of the
  table with a menu, and under it samples of the styles, six a page. A new
  document has twelve styles, on two pages. An asterisk after the name says that
  the table or its cells look otherwise. In Desk Tables a page of the sidebar has
  the same samples, two a line. A new table has the style of new tables, the
  first at the start.
- AC-26. A click on a sample gives its style to the selected tables. Create Style, or
  the button after the last sample, makes a style of the selected table, with a name
  no other has. Create Style from Image makes one of the main color of an
  image. The styles can be renamed, moved by a drag or with Alt and an arrow, and
  deleted. The tables of a deleted style keep their look.
- AC-27. A style leaves the cells the fills, the borders and the letters of their
  own. Clear Overrides and Apply Style takes them off, but not the formats, the
  rules nor the text. Reapply Table Style to Selection does so in the selected cells.
- AC-28. Redefine Style from Selection gives the style the look of the table, with
  what most cells of each part show. The other tables of the style change with
  it, and keep what is their own.
- AC-29. Set as Default Style for New Tables says which style new tables take.
- AC-30. A table copied to another document takes its style along, or finds there the
  one of the same name. Paste and Match Style gives it the style of new tables.
- AC-31. All of it works in a table of a page, of a sheet and of a slide, stays in a
  file of ODF, and each change is one step of Undo.
- AC-32. A rule compares with a cell of another table, chosen with a click there or
  typed as `Table 2::B2`, on another sheet with its name before. It follows that
  table as a formula does, and shows an error when the table is not there. A file
  of ODS has it for the other programs.

## Decided on the record

D-226 has what no reading, guide or standard says about the rules, D-286 about
those that read another table, D-227
about the lines, D-228 about the fills, and D-229 about the styles.

## Not here

- A gradient or a picture as the fill of a part of a table style (NEST-01) comes in phase W7
  (B-345). A cell has them on its own.
- An object pasted in a cell, which becomes the image fill of the cell in Numbers
  (NXVI-27, T082), comes in part 9.

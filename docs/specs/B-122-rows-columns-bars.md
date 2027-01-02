# B-122: rows, columns and the bars of a table

Part 5 of [phase C4](../phases/C4.md). The survey of Pages 16.0 found no
command that reaches the rows and the columns, no bars on the page and no
handles. Those of Numbers and Keynote ask for the same, so each piece is
built once, for a page, a sheet and a slide (rule 34).

## Goal

A person selects, adds, deletes, moves and resizes rows and columns with the
mouse, with the menus and with the keys, as in iWork 16.0. The bars and their
menus look as mockups `tables/517-menu-column` to `tables/522-table-bars`
draw them (D-205).

## Acceptance criteria

### The commands of rows, columns and cells

- AC-1. A command selects the whole rows of the selected cells, and another
  their columns (NS-0131, NS-0132).
- AC-2. Ctrl and an arrow go to the first or the last cell that holds
  something in the row or in the column of the cell in focus. With Shift they
  take the selection there (NS-0133 to NS-0136). A formula that shows
  something counts, and so does a header. The keys are those of the
  spreadsheets of GNOME (D-214).
- AC-3. The selected cells are filled from their first row, last row, first
  column or last column, or from the row above or the column before them
  (NS-0138 to NS-0140). Each command is off when what it copies is empty or
  is not there.
- AC-4. Fit Width to Content gives each selected column the width of the
  longest line of its text as it wraps now. Fit Height to Content takes away the height given
  to a row beyond its text (NS-0123, NS-0124). Rows and columns with nothing
  in them stay as they are. Distribute Rows Evenly shares the height that the
  rows show (NS-0125).
- AC-5. Merge Cells, Unmerge Cells, Delete Row and Delete Column have keys.
  Add Row and Add Column add as many as are selected. With the whole table
  selected they add one, after the headers or at the end of the body, and
  Delete Row and Delete Column take the last one. A table of a page or of a
  slide keeps its width when a column is deleted, and one of a slide keeps its
  height when rows are added or deleted (D-285).
  Insert Current Date and Insert Current Time put a date in the cell (NS-0142,
  NS-0143). Wrap Text says whether the cells wrap, and Reverse Table Direction
  turns the table (NS-0147, NS-0148).
- AC-6. All of them are in Search Commands, in the three apps.

### The bars, the buttons and the dots

- AC-7. While cells are selected, a page, a sheet and a slide show the same
  marks: the letters over the table, the numbers beside it, a round button at
  each corner, and three dots on the selected cells. They take the place of
  the eight handles of the object, and are as big at any zoom. The name of the
  table goes up to give them room.
- AC-8. A click on a letter or a number selects the column or the row. Shift
  and a click take those between, and so does a drag from one that is not
  selected. A double click selects the cells of the body alone (NS-1593).
- AC-9. A drag of a selected letter or number moves what is selected, and a
  line shows where it goes. Rows and columns stay in their part of the table:
  header, body or footer. Formulas follow the cells they read. Escape stops
  (NS-1594). What would cut merged cells stays where it is.
- AC-10. A drag of the edge after a letter or under a number resizes its
  column or row, and with it the others selected whole. A double click fits it
  to what it holds. The size shows next to the pointer, by the preference of
  Show size and position.
- AC-11. The button at the top left selects the table and moves it. The one at
  the top right adds columns, the one at the bottom left adds rows, and the
  last adds both: a click adds one, and a drag as many as it goes over. A drag
  back takes those that hold nothing. With Alt, the last one takes the others
  too, down to one row and one column of the body (NS-1582).
- AC-12. The white dots extend the selection. The yellow one goes to the side
  of the cells under the pointer, and its drag fills the cells beside them
  (NS-1110). Ctrl+\ does the same with the arrows: Enter fills and Escape
  stops (NS-0137).
- AC-13. A right click on a letter, a number or a button opens the menu of the
  column, the row or the table, as mockups `tables/517-menu-column` to
  `tables/519-menu-table` draw them. The arrow that shows by a letter or a
  number under the pointer opens it too (NS-1105). An app has only the items
  of its own commands, and one of a later phase shows off (D-094).

### The Table tab

- AC-14. Row Height and Column Width show the size of the selected rows and
  columns, or of all of them with the whole table selected, in the units of the
  rulers. A number goes to each of them, and rows and columns of different sizes
  show "…". The button Fit beside each one runs the command of AC-4 (PS-0520,
  PS-0521, NS-0352).
- AC-15. With Resize Rows to Fit Cell Contents off, the rows stay at the height
  they show (PS-0522). Text that does not fit is cut after its first lines, with
  the mark of cut text. The row whose text is being edited grows until the
  editing ends, so that the cursor stays in sight (D-216). A row can then be
  lower than its text. LibreOffice and Word keep the heights too.
- AC-16. Header Rows, Header Columns and Footer Rows go from 0 to 5 and leave a
  row and a column of the body (NS-0579, PS-1092 to PS-1095). A row or a column
  added next to a selected header is a header too, and the menus of the bars
  say so (PS-1050, PS-1053). The commands are off when the table has five.

### Headers that stay in sight

- AC-17. Freeze Header Rows and Freeze Header Columns of a table of Desk Tables
  keep its headers at the edge of the window while the sheet scrolls, with the
  bars of letters and numbers (T055, NTAB-20, NS-0119, NS-0121). They are
  switches of the Table tab and items of the menus of the bars, on when the
  table has such headers. The end of the table takes its headers along. Undo
  brings the setting back, and the file keeps it (D-217).
- AC-18. The headers at the edge are the headers themselves. A press there
  selects them, a drag from there goes on among them, and typing there needs no
  scrolling. A cell that comes in sight is not left under them.
- AC-19. Only the part of the page in sight is drawn, also when the headers are
  drawn again over it, and what shows is the same as before.

### Splitting a cell, the cross and the kinds of table

- AC-20. Split into Rows and Split into Columns cut the selected cell in two
  halves, and the other cells of its row or its column go across both, as in
  iWork '09 (T063, NS-1679). The text stays in the first half. A half of a
  header is a header, and of a footer a footer. Merged cells split in the
  middle. The command is off when a half has no room for a line of its text, or
  for a letter across, and when the headers are five already (D-218).
- AC-21. With Alt held, the row and the column of the cell under the pointer
  are tinted, in any table of the page, the sheet or the slide (T081, PS-1081,
  NS-1607, KS-1234). Merged cells count as one.
- AC-22. Search Commands makes a table with headers, a basic one, a plain one
  and one with sums, in the size of a new table of the app (T051, S122,
  NS-0087). The one with sums has a footer row that adds each column but the
  header.
- AC-24. The Table button opens these kinds as small pictures, as mockups
  `writer/62`, `tables/62` and `slides/62` draw them (NS-0588, PS-1458,
  KS-0633). Each page of the popover is a table style, with its dot, and a click
  puts a table of that kind and that style (D-230). Desk Tables has the two
  checklists too. The pages are the first six styles of the document, and that
  of new tables when it is another, whose page shows first (D-231).
- AC-25. A click on the Table button with Alt, or Draw a Table in Search Commands,
  makes the pointer a cross. A drag then draws the frame of a new table with its
  rows and columns, as many as fit in it, on a page, a sheet or a slide (TAB-01,
  KTAB-01). With Alt the frame grows both ways from where the drag started. The
  table takes the frame drawn. A click and Escape draw none (D-242).

### Cells here and there

- AC-26. A press on a cell that is not selected and a drag select the cells between
  the two (TAB-07). With Ctrl held they join those selected. The page scrolls along.
  A drag that starts on a selected cell moves the cells, as before (D-269).
- AC-23. Ctrl and a click add a cell to those selected in its table, or take it
  away when it is selected; on a letter or a number they do it with the whole
  column or row (T074, NS-1613, KS-1236, PS-0959). The last cell stays selected.
  A range that loses a cell keeps the others, and merged cells stay whole.
- The keyboard, Shift and typing work on the place clicked last. What changes
  each cell changes all of them: the look, the format, the borders, the link,
  the comment, Clear, Unmerge, the sizes and Delete Row or Column.
- The dots go away, and so do the commands of one range: Merge, Split and
  Autofill. Sort and Add Row or Column take the place clicked last.
- Copy keeps the place of each cell, with nothing in those between them (D-220).

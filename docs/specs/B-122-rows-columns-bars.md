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
- AC-4. Fit Width to Content gives each selected column the width of its
  longest text in one line. Fit Height to Content takes away the height given
  to a row beyond its text (NS-0123, NS-0124). Rows and columns with nothing
  in them stay as they are. Distribute Rows Evenly shares the height that the
  rows show (NS-0125).
- AC-5. Merge Cells, Unmerge Cells, Delete Row and Delete Column have keys.
  Add Row and Add Column add as many as are selected, and one at the edge
  when the whole table is selected.
  Insert Current Date and Insert Current Time put a date in the cell (NS-0142,
  NS-0143). Wrap Text says whether the cells wrap, and Reverse Table Direction
  turns the table (NS-0147, NS-0148).
- AC-6. All of them are in Search Commands, in the three apps.

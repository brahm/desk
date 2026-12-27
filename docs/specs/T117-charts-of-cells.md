<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Charts of the cells of a table

The seventh part of [phase C5](../phases/C5.md): a chart of Desk Tables shows
cells of the tables of the document, and changes with them. References: "Select
cells to make a chart" and "Modify chart data" of the guide of Numbers 16.0, the
rows NGRF-03 to NGRF-08 and NXVI-56 of the matrix of Numbers, and the rows
NS-0459, NS-1303, NS-1307 and NS-1309 of the survey. Rows of the inventory: T117
and T051. The mode Edit Data References, with its marks over the cells, waits for
its picture (B-272).

## Acceptance criteria

### Making the chart

- AC-1. With a table or cells of it selected, a new chart shows those cells and
  is placed under the table. With nothing selected it has sample data, as before.
- AC-2. The rows of the cells are the series when there are as many columns as
  rows or more, and the columns are the series when there are more rows.
- AC-3. A series has the text of its header as its name. The headers across it
  name the categories. Without a header the series has the letter of its column
  or the number of its row, and the categories have numbers from 1.
- AC-4. Cells chosen in several places, or in several rows, make one chart. The
  headers and footers of the table are never values, unless they are all that is
  selected.

### Following the cells

- AC-5. The chart shows the values of its cells at once when they change, also
  when a formula gives them. An empty cell and a cell with text have no value. A
  duration counts by its days, and a date by its day.
- AC-6. A row or a column put between the cells of a chart enters it, and so
  does a row added at the end of a table whose whole column the chart shows. One
  that is deleted leaves the chart. Undo brings back both the cells and the chart.
- AC-7. A sort, a move of cells and a new name of the table or of its sheet keep
  the chart on its cells.
- AC-8. When the table of a chart is deleted, the chart stays and has no data, as
  the guide says. Undo brings back both. In the same way a series leaves the chart
  with its row or its column.
- AC-9. The labels and the axis of values take the format of the cells while they
  have none of their own.

- AC-15. A bubble chart of two series takes the sizes from the cells of the second,
  as one with data of its own does.

### Copies and files

- AC-10. A chart moved or resized keeps its cells. A copy on any sheet of the
  document reads the cells of the first one. In a document of text or a
  presentation the copy has the values alone, in their formats (NGRF-08).
- AC-11. A chart with its own data that is pasted on a sheet keeps it (IOP-22).
- AC-12. The file keeps which cells a chart shows. LibreOffice changes the chart
  with them, and Desk shows the cells of a chart that LibreOffice made (B-357).
  Other programs see the values that the cells had when the file was saved.
- AC-13. A chart reads a million cells at most, and those of a document four
  millions. Past that a chart keeps its last values, so that a file cannot hold the
  app.

### Its data

- AC-14. The values of a chart of cells are typed in the table. Edit Data chooses its
  cells there ([C5-chart-references](C5-chart-references.md)), and the panel of the
  data stays closed.

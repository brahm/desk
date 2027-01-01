<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The cells of a chart, chosen on the sheet

The seventh part of [phase C5](../phases/C5.md), after
[T117-charts-of-cells](T117-charts-of-cells.md): the mode Edit Data References of
Numbers 16.0, where the cells of a chart are marked on their tables and changed
with the pointer. References: "Modify chart data" and "Select cells to make a
chart" of the guide of Numbers 16.0, the rows NS-0196, NS-0459, NS-0511, NS-0512,
NS-1162, NS-1309 and NS-1660 of the survey, NGRF-03 to NGRF-05 of the matrix, and
pictures tables/564 and tables/565. Row of the inventory: T117.

## Acceptance criteria

### The mode

- AC-1. Edit Data, in the Chart tab, in the menu of a chart and below the chart,
  opens the mode for a chart of cells. So does a double click on it. A chart of a
  sheet that has data of its own has Add Chart Data below it, which opens the mode
  too: the first cells chosen take the place of its data. The first cells of the
  chart on the sheet scroll into sight.
- AC-2. A bar at the foot of the window has the menu that says what the series are, a
  hint and Done. The tabs of the sheets stay under it, so that cells of another
  sheet can be chosen.
- AC-3. Done, Escape and a press on anything that is no cell of a table end the mode.
  So do a lock of the chart and its end. Another sheet does not end it.
- AC-4. The tab of each sheet that has cells of the chart has a dot while the mode
  is on.

### The marks

- AC-5. The cells of each series have an outline and a tint in the color of the
  series, with a dot at two corners. The cell of its name has an outline alone. The
  marks are those that the references of a formula have.
- AC-6. The table that has cells of the chart shows its letters and numbers. The
  one of the line of each series is in the color of the series, with an arrow.

### Changing the cells

- AC-7. A drag over cells of any table adds them as series: a series for each row,
  or for each column when the columns are the series. A press on one cell adds it.
- AC-8. A press on the header of a row adds the row when the rows are the series, and
  one on the header of a column its column when the columns are. A press on a letter
  or on a number does the same. The header of the other way adds nothing.
- AC-9. A drag of a dot takes more or fewer cells into its series, along its line. The
  names of the categories go along with the first series.
- AC-10. The arrow of the letter or the number of a series, and a secondary click on
  it, open a menu with its name and Delete Series.
- AC-11. Plot Rows as Series and Plot Columns as Series turn the same cells the other
  way. A scatter and a bubble chart have Share X Values in the same menu.
- AC-12. Each change is in the chart at once, as one step of the history, and Undo
  and Redo bring it back with its marks. The series that stay keep their looks.
- AC-13. A chart whose last series is deleted shows nothing, and takes the next cells
  chosen.

### The cells and the place of a series in the Inspector

- AC-14. For a chart of cells, the Series tab, and the Wedges and Segments tabs, have
  the group Data. With one series chosen, or in a chart that has only one, it shows
  the references of its values and of its name. A scatter chart has those of the X
  and the Y values, and a bubble chart those of the size too. Several parts stand
  between commas. A chart with data of its own has no such group.
- AC-15. References typed there take the place of those of the field. One that names
  no table is of the table of the field. A part of the values is one line of cells,
  and a name is one cell. An empty name leaves the series without one. A text that
  names no such cells rings, changes nothing and goes back to what it was. The table
  keeps its cells. The button of the field opens the mode with the marks.
- AC-16. Order shows the place of the series. Another number takes it there with its
  look, and it stays chosen. While all the series show, the row says Multiple and is
  off.
- AC-17. The tab of the axis of the categories has Label Cells with the references of
  their names. Empty, the categories have the numbers of their place.

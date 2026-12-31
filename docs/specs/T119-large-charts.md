<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Charts with a large number of points

The seventh part of [phase C5](../phases/C5.md): a chart with many points shows
a sample of each series, so that it is drawn at once. References: "Modify chart
data" of the guide of Numbers 16.0, and the rows NXVI-56 and PXV-50 of the
matrices. Row of the inventory: T119. The row Large Data Set of the Chart tab,
which tells about the sample, is AC-2 of [C5-chart-panes.md](C5-chart-panes.md).

## Acceptance criteria

- AC-1. A column, bar, line or area chart, stacked, mixed or with two axes too,
  draws up to 2,000 categories, and up to 20,000 points of all its series. One
  with more shows a sample of its categories. With many series the sample has 100
  categories at least.
- AC-2. The sample has categories from the whole chart, in their order. In every
  part of the chart it keeps the lowest and the highest value of each series or
  stack. No peak is lost. Of 100 series or more, it keeps the lowest and the
  highest value of all of them.
- AC-3. The data of the chart, of the table and of the file stay whole. A chart of
  any other kind, and an interactive one, shows all its points.
- AC-4. The range of the axis, the trendlines with their equation, the error bars
  and the reference lines come from all the values.
- AC-5. A click on a part of the chart finds the category that the part shows.
- AC-6. Custom intervals of the labels count the categories of the whole chart.

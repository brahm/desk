<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Chart styles

The eighth part of [phase C5](../phases/C5.md): the styles at the top of the Chart
tab, that keep the whole look of a chart. References: "Use chart styles" of the
guides of Numbers and Keynote 16.0, the rows NS-0445, NS-1314, NS-1729, NS-1730,
NS-1753, KS-0408, KS-0978 and PS-0549 of the surveys, NXVI-48, KXVI-58 and PXV-53 of
the matrices, and pictures 14, 23 to 25, 562 and 568. Rows of the inventory: T127,
S133 and W080.

## Acceptance criteria

### What a style keeps

- AC-1. A style has the looks of the series in their order: fill, opacity, stroke,
  shadow, data symbols, and the text of the labels. It has the text of the chart and
  that of each part of it, the gridlines, the background, the border, the shadow of a
  group, the corners, and the frame of the legend. Past its last look, the next series
  takes the first one again.
- AC-2. What a chart draws stays with the chart: its type, its data and names, its
  labels, error bars, trendlines and reference lines, the way its lines go, its scale,
  and the place of the legend.
- AC-3. The style of a chart has six looks in the least, also those of the series that
  the chart would have with more data.
- AC-4. It can have only the looks of the series that the chart draws.

### The styles of a document

- AC-5. A new document has twelve styles with names. The first six are the colors of
  new charts, each starting from another one. The others are Pastel, Dark, Gray,
  Gradients, Dark Gradients and Textures. A new chart looks as the first.
- AC-6. A chart knows the name of the style that it was given. To redefine a style
  changes the style and the chart that gives the look. The other charts of the style
  take it when they are given the style again.
- AC-7. A style moves to another place, and a style is deleted. Charts keep their
  looks. The last style stays.
- AC-8. The file keeps the styles with their pictures, and the style of each chart. A
  file of an older Desk, whose styles have only fills and a text, opens with them.

### The group Chart Styles

- AC-9. The group is at the top of the Chart tab, as that of the table styles. Its
  first row has the name of the style of the chart, with an asterisk when the chart
  looks otherwise, and "(default)" for the style of new charts.
- AC-10. Under it are the samples, six a page, on two pages at least. Each is a chart
  of the type of the one selected. A click gives the style to the chart. After the
  last is a + that adds a style.
- AC-11. A drag moves a sample to the place of another, on another page too, and Alt
  with an arrow does the same.

### The commands

- AC-12. The menu of the first row has Copy Style, Paste Style, Apply Chart Style,
  Redefine Style from Selection, Create Style, Create Style from Image and Delete
  Style. Apply and Redefine are on while the chart looks otherwise than its style.
- AC-13. Create Style, and the +, ask which looks the style takes: All Series Styles,
  or Only the Series Shown, each with how many they are. The new style comes last, and
  is that of the chart.
- AC-14. The menu of a sample has Apply Chart Style, Redefine Style from Selection,
  Create Style from Image and Delete Style, for that style.
- AC-15. Redefine Style from Selection asks the same when the chart has fewer than six
  series.
- AC-16. Delete Style is off while there is one style. Each command is one step of the
  history.
- AC-17. Create Style from Image, and an image dropped on a sample, make a style after
  the others in the colors most seen in the image. With fewer than six colors, lighter
  ones follow. The rest of the look is that of the style. The chart stays as it is.

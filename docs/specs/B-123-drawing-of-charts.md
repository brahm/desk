<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The drawing of charts

Part 2 of [phase C5](../phases/C5.md): what the model of a chart lacks, drawn on a
page, a sheet and a slide, and kept in the file. The panes that change it are part 3.
References: the pages of the guide of Numbers on the look of a chart (NS-1310 to
NS-1313), the rows of the groups Chart, Axis, Series and Other charts of the
survey (NS-0446 to NS-0510), and the same rows of Pages and Keynote. Rows
of the inventory: T121 to T126, T128 to T131, S132 and S134. Backlog: B-123, B-304.

## Acceptance criteria

The lines:

- AC-1. The major and the minor gridlines of an axis each have a kind (solid, dashed or
  dotted), a colour, a width and a shadow that can be off. The gridlines between the
  categories have them too, and the radial lines of a radar chart.
- AC-2. The tick marks of an axis are inside the plot, centred on its edge or
  outside it, or there are none.
- AC-3. The error bars of a series have a line of their own, a shadow, and the ends of
  a line of Desk. New ones end in a bar.
- AC-4. A trendline and a reference line have a line and a shadow of their own.
- AC-5. The outline of a series, the outline of its symbols and the line that connects
  its points are solid, dashed or dotted. The symbols have an outline of
  their own, and one is a triangle that points down.
- AC-6. A moving average shows its name, and no equation and no R².
- AC-7. A chart of an older file has the lines that it had, and one saved comes back the
  same.

The fills and the shadows:

- AC-8. The plot of a chart in 2D has a background, which is a colour, a gradient or a
  picture, and a line around it. A pie, a donut and a radar chart have the background
  alone, and a chart in 3D has neither.
- AC-9. A series has any fill that an object has: a colour, a gradient at an angle, a
  gradient of several colours or a picture. In 3D its sides are darker.
- AC-10. The columns, bars, areas and slices of a chart cast a shadow each, or one
  together. Lines, points, bubbles and radar charts have it on or off. A shadow has a
  blur, an offset, an opacity, an angle and a colour.
- AC-11. The pictures of a chart come back from its file. When one cannot be read, the
  background goes away and the series takes the colour of a new one.

The labels:

- AC-12. The numbers of a value axis, of the value labels and of the sums have the formats
  of a cell, or that of the data, between a prefix and a suffix. In a pie, a donut
  and a stack in percent, the format of percentages is of the part of the whole. The
  numbers of an older file show as they did, and an older Desk reads those of now.
- AC-13. A stacked chart can show the sum of each stack past its end, with a format, a
  text and a distance of its own. The plot leaves room for the sums.
- AC-14. The label of a point of a scatter or a bubble chart shows its x, its y or its
  size, and the name of its series. It has nine places. The points of lines, areas and
  radar charts have the same places, and the points of an area have labels too.
- AC-15. A value label or an error bar that would cover another can be left out. A new chart
  does so, and one of an older file shows them all, as before. Error bars are in every
  chart in 2D but a pie, a donut and a radar.
- AC-16. The labels of the categories show at each category, at every few of them, or at
  as many as have room, with the last one or not. A new chart shows those that have
  room. The name of its series can be at the foot of each bar.
- AC-17. The value axis of a chart in 3D is at its left or at its right.

The pie, the donut and the radar:

- AC-18. When the labels of a pie or a donut are outside it, a line can lead from each
  slice to its label. The line is straight, or has an elbow and ends in one of two
  columns of labels. It has a kind, a colour, a width and two ends. The pie gets
  smaller, so that no label leaves the frame.
- AC-19. The title of a donut is over it or in its hole.
- AC-20. A series of a radar chart is an area, a line or both, and the line is straight
  or curved. The chart turns by an angle. The radial lines can go past the edge of the grid,
  the names of the categories have a distance from it, and both axes have tick marks.

Mixed charts, charts in 3D and the legend:

- AC-21. Each series of a 2-axis chart goes by the first or the second value axis. The
  bars of a mixed and of a 2-axis chart have round corners as those of any other.
- AC-22. The scene of a chart in 3D has seven lights. The series of a line and of an area
  chart in 3D are one behind the other, with a gap that can change.
- AC-23. The legend is over the plot, or in a frame of its own anywhere, and then the plot
  takes its room. It has a fill, a line around it and a shadow. The name of a line has
  the line and its mark beside it.

In other programs (B-352):

- AC-24. The chart object of an ODF file has the look that ODF has a place for: the axes
  with their titles, marks, gridlines and numbers, the legend, the plot, and the fills,
  lines, marks, labels, error bars and trendlines of the series. A pie or a donut has the
  same slices there as in Desk, and one of another program has them in Desk.
- AC-25. A chart of a file of another program shows in Desk with the look that the file
  says: the axes with their titles, marks, gridlines, numbers and scale, the text of each
  part, the plot, and the fills, lines, marks, labels, error bars and trendlines of the
  series, or the slices. What the file leaves out, as LibreOffice does, is as ODF says.
- AC-26. The chart object has the sizes of the bubbles and the amounts of error bars that
  each point has of its own. It has the pictures that fill a series, the plot or the legend,
  each once in its folder. Desk reads all of them there.

Charts in the files of Word (B-366):

- AC-27. A chart goes to Word as a chart of Word, with a sheet that has its data, so the
  person can change both there. The fourteen types and those in 3D go, with the look of
  the parts that Word has too. Back in Desk, the chart has the same data and the same
  look. A chart that Word made opens with its data and its look, with the colors of the
  theme when a series has none of its own.

Charts in the files of iWork (B-365):

- AC-28. A chart of a Pages '09 file opens with its data, its type and its look: the
  colors, the lines and the marks of each series, the labels, the error bars, the
  trendlines, the axes, and the font and the size of each text. It stands where Pages has
  it, and turned as there. A logarithmic axis ends at the first power of ten over its
  values. A chart in 3D is left out, and the Warnings window lists it.

## Decided on the record

What no guide says is in D-244 for the lines, in D-245 for the fills and the shadows, in
D-246 for the labels, in D-247 for the pie, the donut and the radar, in D-248 for the
mixed and 3D charts and the legend, in D-249 for the charts that other programs open, in
D-277 for those that they made, in D-279 for those in the files of Word, and in D-280 for
those in the files of Pages '09.

## Not here

- The controls of all this are part 3 of the phase, and the click that selects a part
  of a chart is part 5.
- A file of Desk has the whole chart as `desk:chart`, and LibreOffice shows the ODF one
  beside it.

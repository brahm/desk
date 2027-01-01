<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The panes of a chart

The third part of [phase C5](../phases/C5.md): the tabs of the Inspector for a
chart, by the mockups 14 to 16, 23 to 25, 63, 114 to 116, 530 to 551, 560 and 561.
References:
the guides of iWork 16.0 on charts, and the rows of SF-54 to SF-57 of the
surveys. What each option draws is in
[B-123-drawing-of-charts.md](B-123-drawing-of-charts.md). Rows of the inventory:
T116, T121 to T131, S129, S130, S132 and S134.

A row is there only for a chart that can use it. Each change is one step of the
history and shows at once, on a page, a sheet and a slide.

## The Chart tab

- AC-1. Its groups come in this order: Chart Styles, Chart, Chart Font,
  Interactive Chart, Chart Colors, 3D Scene, Radar Chart, Rounded Corners, Gaps,
  Background and Border, and Shadow.
- AC-2. A chart that draws a sample of its points has the row Large Data Set, with
  how many points it has (T119).
- AC-3. A donut with a title has Title Position, with Top and Center. A chart in 2D
  that is not round has Border, which gives its plot a black line of 1 point or the
  line that the chart had.
- AC-4. 3D Scene has Depth, Lighting Style with the seven lights, and Rotation X and
  Y. Charts of bars add Bar Shape. Show Bevels is there for a stack of bars and a
  pie, and for another chart that already has bevels. Cylinders have none.
- AC-5. Radar Chart has Grid Shape, Style with Area, Line and Both, and Rotation
  Angle.
- AC-6. Rounded Corners and Outer Corners Only are there for bars in 2D, also in
  mixed and 2-axis charts.
- AC-7. Gaps has Between Columns or Between Bars. With more than one bar in each set
  it has Between Sets too. Lines and areas in 3D have Between Series.
- AC-8. A chart in 2D has a background of any kind of fill. One that is not round
  has the kind, the color and the width of its border too.
- AC-9. Shadow has No Shadow, Individual and Group for bars, areas and round charts
  in 2D, and a switch for the others. It is that of all the series: a change of the
  color, the angle, the offset, the blur or the opacity goes to each. A pie in 3D
  has none.

## The Axis tab

- AC-10. Buttons at the top choose the axis whose rows show. They are Value (Y) and
  Category (X). Charts of lying bars have Value (X) and Category (Y), those of points
  Value (X) and Value (Y), and those with two axes Value (Y1), Value (Y2) and
  Category (X). A radar has Value and Category. Another chart keeps the axis chosen,
  or shows its first. To choose one is no step of the history.
- AC-11. Axis Options has Axis Name with its field, and Axis Line. The axis of the
  categories of bars side by side adds Series Names. A radar has no names, and an
  axis of values in 3D no line.
- AC-12. Axis Scale has Linear and Logarithmic, and Percentage for a stack. Minimum
  and Maximum show where the axis goes. They can be typed when Fixed Minimum or Fixed
  Maximum is on, which starts from the value shown (B-298). Major Steps can be Auto.
  Minor Steps is there in 2D. A logarithmic scale has no steps, and a radar no other
  scale than Linear.
- AC-13. Value Labels has the format of the numbers with its options, Prefix, Suffix,
  Show Minimum Value, and Label Angle. The formats are Number, Currency, Percentage,
  Fraction, Scientific, Date & Time and Duration. A chart in a spreadsheet can have
  Same as Source Data, that of its cells. An axis in 3D that stands has Label
  Position, with Automatic, Left and Right, in place of the angle.
- AC-14. A label takes a custom format as a cell does: to create one gives it to the
  label, to edit it changes every label and cell that has it, and to delete it leaves
  them without it.
- AC-15. Category Labels are None, Auto-Fit, Show All or Custom Intervals, with Show
  Every and Show Last Category. Those of a radar have Distance from Edge.
- AC-16. Label Angle is one of Left Vertical, Left Diagonal, Horizontal, Right Diagonal
  and Right Vertical, or Custom with a field in degrees. A radar writes its labels at
  their angle too.
- AC-17. Reference Lines has a row for each line, with the value that it marks, which
  opens to Kind, Name, Show Name and Show Value. A custom line has its Value, first
  that of the line before. An axis has five at most. Stacks, charts with two axes,
  radars and charts in 3D cannot add one, and list those that they already have.
- AC-18. Gridlines has the kind, the color, the width and the shadow of the major and
  of the minor ones. The axis of the categories has one kind, and in a radar it has
  Radial Lines and Extend Radial Lines in its place. The second axis has none. A line
  that shows again looks as it did.
- AC-19. Tick Marks are None, Inside, Centered or Outside. An axis of values has Minor
  Tick Marks too, as in iWork '09, half as long. In 3D it has none of them, and no
  minor gridlines.

## The Series tab

- AC-20. The list Series has All Series and each series that the chart draws, by its
  name. To choose one is no step of the history. With All Series, a row shows what
  the series share, or that they have different values, and a new value goes to each
  of them. A chart of points lists the series of its y values.
- AC-21. A series of a mixed or of a 2-axis chart has Show Series As, with Columns, Lines
  and Area. That of a 2-axis chart has Plot On too, with Y1 and Y2. All Series has
  neither.
- AC-22. Value Labels has the format of the numbers with its options, Prefix, Suffix,
  Position and Fit Automatically. Bars have Outside, Inside End, Middle and Inside
  Base, and those of a stack all but the first. A point has nine places. The row
  Position goes away while bars and points are chosen together.
- AC-23. A scatter chart adds Show Series Names, and Value Shown with X and Y. Its
  labels show one of the two, both or none. In a bubble chart the group is Bubble
  Labels, Value Shown has Size too, and there is no Fit Automatically.
- AC-24. Bubble Data has Size Values As, with Bubble Area and Bubble Diameter, Show
  Negative Bubbles, and Bubble Size.
- AC-25. A stacked chart in 2D has Summary Labels, with the rows of the format, Prefix,
  Suffix and Offset.
- AC-26. Data Symbols has None and five symbols, for lines, areas, radars and points. A
  symbol has a size, which can be Auto. None hides the points of a scatter chart. An
  area has its own symbol, first None.
- AC-27. Connection Lines are Straight or Curved for a line and a radar. A scatter
  chart has No Line too. An area has none.
- AC-28. Trendlines has None and six kinds. A polynomial has Order, and a moving
  average Period. Name is that of every trendline of the chart. Show Equation and Show
  R² Value are there for all but a moving average. Stacks and radars have no
  trendline.
- AC-29. Error Bars are None, Positive and Negative, Positive Only or Negative Only.
  Use is Fixed Value, Percentage, Standard Deviation or Standard Error, and all but the
  last have a Range. Fit Automatically leaves out one that covers another. Charts of
  points have those of the X and of the Y axis apart.
- AC-30. A chart in 3D has Value Labels alone. An interactive chart has no trendlines,
  no error bars and no lines that join its points.

## The Wedges and the Segments tab

- AC-31. A pie has the tabs Chart, Wedges and Arrange, and a donut Chart, Segments and
  Arrange. The list at the top has All Wedges, or All Segments, and each slice by its
  name, as the list Series has.
- AC-32. Labels has Data Point Names and Values, each on or off for all the slices or
  for one.
- AC-33. The format of the values has the options, Prefix and Suffix that a series has. In
  the format of percentages, a label shows the part of the whole. A slice can have a
  format of its own.
- AC-34. While a slice has a label, Label Options has Distance from Center, and Leader
  Lines has None, Straight and Angled. The line has a kind, a color, a width and an end
  at each side. They are of all the slices.
- AC-35. Wedge Position has Distance from Center, of all the wedges or of one, and
  Rotation Angle, of the whole pie. Segment Position has the angle alone.
- AC-36. Inner Radius, a slider, is first in the Segments tab.

## The Style tab

- AC-37. While one series or slice is chosen, the tabs are Chart, then Series, Wedges or
  Segments, and Style. The tab in front stays when another one is chosen, and the keyboard
  stays on the list. All Series brings back the tabs of the whole chart, and so does the
  selection of another object.
- AC-38. Fill is there for bars, areas, slices, bubbles and what is drawn in 3D. It has No
  Fill, Color, Gradient, Advanced Gradient, Image and Tinted Image, as an object has.
  Opacity, which iWork '09 has for a series, is that of its fill and of its outline.
- AC-39. Stroke has a kind, a color and a width. It is None at first, except for slices and
  bubbles, whose white line shows as it is drawn. A radar has its line in place of it. A
  chart in 3D has the group only to take away an outline that it has.
- AC-40. Data Symbol has the symbol, its size, its fill and its stroke. The fill is Color of
  the Series at first. A series without symbols has the first row alone.
- AC-41. Connection Line has No Line for points, Straight or Curved, and the kind, the color
  and the width of the line. None hides the line and leaves the symbols. The line that comes
  back looks as it did. The line of a radar has a color apart from its area.
- AC-42. Shadow is of the series alone, with the rows of an object. A change of it ends the
  shadow that the series cast together. A pie in 3D has none.

## Chart Colors

- AC-43. Chart Colors has the row Colors, with a picture of the fills of the first six
  series and a button. It is not there for lines in 2D, as in iWork.
- AC-44. The button opens the sets of Desk: two pages of colors, six gradients and six
  textures. Each has a name, and the set that the chart has is marked.
- AC-45. The chart shows a set while the pointer is over it, and the document stays as it
  is. A click gives the set to all the series in one step, from the first fill again after
  the last.

## The types of chart

- AC-46. The Chart button opens the types of iWork 16.0, each with its picture and its
  name: 14 in 2D, 8 in 3D and 4 interactive, behind three buttons. A page has the colors
  of one chart style, for the first six of the document. The next form opens on the same
  page. A click puts a chart of the type in the look of the style. Insert > Chart lists
  the same types.
- AC-47. The row Chart Type of the Chart tab has a picture and the name of the type, and
  a button that opens the 26 types in the colors of the chart, with its own marked. A
  click changes the chart in one step of the history. An interactive chart has the group
  Interactive Chart, and no other chart has it.
- AC-48. With Alt on the Chart button or on a type, the pointer becomes a cross and the
  next drag draws the frame of the chart, as in iWork '09 (GRF-03, KGRF-01). Alt during
  the drag grows it both ways, and a click or Escape draws none. On a sheet the chart
  shows the cells that were selected. Draw a Chart in Search Commands draws columns.

## A series and a slice chosen with a click

- AC-49. A click on a chart selects the chart. The next click on one of its series, or of
  its slices, chooses that series, and the tabs of the Inspector follow it as they follow
  the list of the Series tab. The one in front is chosen, and a line can be a few pixels
  away. A click on the chart where no series is chooses the whole chart again. The series
  chosen has a line around each of its shapes. Its bars have handles on their corners too,
  while there are 100 of them at most.
- AC-50. A click with Ctrl adds a series to the ones chosen, or takes it out. With a series
  chosen, Select All chooses them all, and Escape goes back to the whole chart. Delete
  only rings the bell, since the data of a series go in the editor of the data. None of
  this changes the document. A locked chart has no series to choose.
- AC-51. A double click on a slice of a pie or of a donut chooses it at once. On the other
  charts it opens the data.
- AC-52. A drag of a chosen slice of a pie moves all the chosen ones out, or back in, along
  the direction of the one dragged. It goes from none to the length of the radius. The
  chart shows it during the drag, and the drag is one step of the history.
- AC-53. With several series chosen, the rows of the Series tab show Different Values where
  they differ. Those of the Style tab show the look of the first. A change goes to each of
  the chosen ones, and the others keep their look.

## The text of a chart

- AC-54. The text of the whole chart, or of one of its parts, has a font, a face of the
  font with its weight, a size, italic, underline, strikethrough, a color, a background and a
  shadow (T121, GRF-08). The background is behind the letters and 2 points past them on
  each side. A title is bold until its own text says otherwise. The three formats of Desk keep all
  this. The object for other programs has the weight, the lines and the shadow of each
  part, and the background of the title.
- AC-55. Chart Font has Text Of, Family, Type, Size, Style and Text Color. Type lists the
  faces of the family, and Style has Bold, Italic, Underline and Strikethrough. Use Chart
  Font shows for a part with a text of its own, and gives it that of the chart again.
- AC-56. Text Of lists the whole chart, the title and the legend. A chart with axes adds the
  labels of each one, its name and its reference lines, and a stack that shows its sums adds
  Summary Labels. The series come last.

## The title and the legend chosen with a click

- AC-57. A click on the title or on the legend of the selected chart chooses it, and a
  double click chooses it at once. It has a line around it and a handle on each side: square
  ones for the legend, and round ones for the title, which pull nothing. Escape goes back to the
  whole chart. Delete takes the title or the legend away, in one step. One of them is chosen
  alone, and a click with Ctrl adds none.
- AC-58. A drag of the chosen legend moves it, and its handles change its width. The arrows
  move it one point, and ten with Shift. It stays inside the chart, and its place and its
  width grow and shrink with the chart. A legend that is moved takes no room from the plot. Its
  height is that of its names.
- AC-59. The title has the tabs Chart, Title and Arrange. Title has Alignment with four
  buttons, Font, Text Background and Shadow. A new title is in the middle. One in the hole of
  a donut has no alignment.
- AC-60. The legend has the tabs Style and Arrange. Style has Font, Text Background, Fill,
  Stroke and Shadow. The shadow is that of the box, and of the names and the samples when
  nothing fills it. Arrange has the width, X and Y, in the units of the preferences.

## The labels chosen with a click

- AC-61. The labels of each axis, the name of each axis and the words of each reference line
  have a text of their own (T121). In a file of an older Desk, the name of an axis, the second
  value axis and the reference lines are in the text of the labels. They keep it when those
  labels change.
- AC-62. A click on labels of the selected chart chooses all those of the same part, and a double
  click chooses them at once. They are the labels of an axis, its name, the words of a
  reference line, the value labels of a series or of a slice, and the sums of the stacks. Each
  label has a line around it and a round handle on each side, that pulls nothing. A label is
  over the series that it covers. Escape and Delete are as for the title: Delete hides the
  labels chosen, in one step.
- AC-63. They have the tabs Chart and Labels. Labels has the rows of the Axis, the Series or the
  Wedges tab about them, but the switch that hides them. Then come Font, Text Background and
  Shadow, that change these labels alone.

## The lines chosen with a click

- AC-64. A click on error bars, a trendline or a reference line of the selected chart chooses it,
  and a double click chooses it at once (T124, T125). The error bars of a series are one part,
  and those of its x values another. The words beside a trendline choose it too, and those of a
  reference line are labels, as AC-62 says. Each line shows its own color, with a round handle
  on each end, that pulls nothing. Escape goes back to the chart. Delete takes the line away, in
  one step, and the chart is chosen again.
- AC-65. Error bars have the tabs Chart and Error Bars, with Bar Style: Ends, and the kind, the
  color and the width of the line. A trendline and a reference line have a Stroke in the tab
  Trendline or Reference Line. All have the group Shadow. They change the line chosen alone. A
  new trendline is a solid line of 2 points, and a new reference line one of 1.75 points. The
  lines of older files keep their look.

## A fill dragged onto one series

- AC-66. A drag from a picture of Chart Colors takes the fill under the pointer, as in iWork '09
  (GRF-11). The picture is that of a set, or of the colors of the chart. Over a series or a slice
  of the selected chart, that one shows the fill, and a drop gives it in one step. The others keep
  theirs. A drop beside the series, or on a locked chart, does nothing.

## The names typed where they stand

- AC-67. A double click on the title of a chart goes into its text, and so does Return with the
  title chosen (PS-3288). It is the same with the name of an axis, the name of a trendline and that
  of a reference line. A field shows over the text, with the whole text selected.
- AC-68. Return, a click elsewhere and a save put the text in the chart, in one step. Escape leaves
  it as it was. The part stays chosen. A title or a name of an axis with no text goes away.
- AC-69. The field is level, also over a name that is turned, and stays inside what is in sight. A
  locked chart opens none.

## The parts chosen with the keyboard

- AC-70. Return with a chart selected chooses its first part, as it goes into a group and into
  the cells of a table. Tab goes on to the next part, and Shift+Tab to the one before, going
  around at the ends. Escape goes back to the chart, where Tab goes to the next object again.
- AC-71. The order is the title, the legend, each axis with its labels, its name and its
  reference lines, and each series with its labels, its error bars and its trendline. The sums
  of a stack are last. Only what the chart draws is there, and all that a click can choose.
- AC-72. The screen reader says the name of each part. The keys do nothing to a locked chart.

## A chart in 3D turned on the page

- AC-73. A selected chart in 3D has in its middle the round handle of a 3D object. A drag to
  a side changes Rotation Y, with the front going the way of the pointer, and a drag up or
  down changes Rotation X. Both stay within what the Chart tab gives.
- AC-74. The chart turns on the page during the drag, which is one step. A press alone changes
  nothing.
- AC-75. The handle does not show on a locked chart, on one in 2D, or while a part of the
  chart is chosen.
- AC-76. Each degree changes the drawing. From the left, the boxes and the ribbons show their
  left side, the wall behind them goes to the left, and each covers the side of the one
  behind it. A pie in 3D lies, so Rotation Y turns it around its middle.

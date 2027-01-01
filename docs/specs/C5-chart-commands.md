<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Commands of a chart

The first piece of the ninth part of [phase C5](../phases/C5.md): the commands that
the menu Format > Chart and the context menu of a chart have in iWork. References: the
rows NS-0197 to NS-0200, NS-0304, NS-1165, NS-1166, KS-0153 to KS-0156, KS-0798,
KS-0799, PS-0244, PS-0247, PS-0250, PS-1023, PS-1024 and PS-1123 to PS-1133 of the
surveys, and picture 563. Rows of the inventory: T121 and S132. Backlog: B-304.

## Acceptance criteria

### The parts of a chart

- AC-1. Search Commands has a command for each of these: the title, the legend, the
  border, the name and the labels of the Y, Y2 and X axes, the names of the series, and
  the value labels.
- AC-2. A command says what it does to the selected chart: Hide Title when the title
  shows, and Show Title when it does not.
- AC-3. A command does what its row of the Inspector does, in one step of the history
  with the same name.
- AC-4. It is off with no chart alone, with a locked chart, and for a part that the
  chart never has. A pie has no axes and no border, and only a 2-axis chart has a Y2
  axis.
- AC-5. The Y axis is the one that stands. In a bar chart it is that of the categories,
  as the Axis tab names it.
- AC-6. The context menu of a chart has Copy as PDF, Edit Chart Data, and the commands of
  the title, the legend and the border.

### Copy as PDF

- AC-7. The clipboard gets the chart as a PDF as large as its frame, and as PNG for the
  programs that take no PDF. Nothing changes in the document, so a locked chart is copied
  too.
- AC-8. A paste in Desk puts a picture that stays sharp at any size, as large as the
  chart: in the line of the text that is edited, else in the middle of the page, the
  sheet or the slide.
- AC-9. Other programs can put a PDF on the clipboard too. It is read with the bounds of
  the other pictures, and a PNG or a JPEG of the same picture takes its place when it
  cannot be read.
- AC-10. Search Commands has Chart Type, with the 26 types. It changes each unlocked chart
  among the objects selected, as one step, also when a table or an image is selected with it.

## Decided here

What the PDF has in it, how large the picture is, and where a paste puts it are in
D-272.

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

## Decided on the record

What no guide says is in D-244.

## Not here

- The controls of all this are part 3 of the phase, and the click that selects a part
  of a chart is part 5.
- An ODF chart of another program keeps its own lines when phase C6 reads them. A file of
  Desk has the whole chart as `desk:chart`, and LibreOffice shows the ODF one beside it.

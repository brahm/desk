# B-125: the panes of text

Part 5 of [phase C3](../phases/C3.md). The rows of B-125 in the three
surveys say what iWork 16.0 does, and the mockups `*-format-text-*`,
`*-format-shape-text` and `writer-format-table-text` of
[docs/mockups](../mockups/README.md) draw it (D-157). Each pull request of
the part adds its criteria here.

## Goal

The text of a page, a sheet and a slide is formatted with the same three
tabs, Style, Layout and More, and that of a box or a shape in its Text tab.
What a tab shows follows the kind of text, never the app.

## Acceptance criteria

The Style tab (mockup 10 of each app, and 403):

- AC-1. The card over the tabs has the name of the paragraph style, a `*`
  after it when the text overrides the style, and Update only then. A click
  on it opens the styles of the document, under a heading with a button for
  a new one.
- AC-2. Family is a row that names the font and opens the font chooser. Type
  lists the faces of that family. The buttons of the style and those of the
  alignment stand apart from each other, with Right to Left last.
- AC-3. The rows of Font are Family, Type, Size, Style, the fill of the
  letters, Saved Fills, Advanced Options and Character Style, in this order.
- AC-4. Line Spacing has the kinds Lines, At Least, Exactly and Between, and
  Spacing Between Lines has its measure, in lines or in points. A change of
  the kind keeps the lines about where they are (D-180).
- AC-5. Indent has two buttons, which are the commands Decrease Indent and
  Increase Indent of Search Commands too. An item of a list goes one level
  out or in, with the items under it. Another paragraph moves by one default
  tab, with its first line, and from the right in a text that runs from
  right to left (D-180).
- AC-6. Decrease Indent is off for a paragraph with no indent and an item at
  its first level. Both are off with a chart or a table selected beside a
  shape. An indent leaves 18 points of the column.
- AC-7. Outline shows Outline Style, Outline Color and Outline Width while
  it is on. The line goes around the letters, over what fills them. A
  document keeps it, and so do the files of ODF. The outline of a file from
  Pages, ODF or Word is a fine line around empty letters, as it is there.
- AC-8. The fill of outlined letters has No Fill too, which leaves the line
  alone. Another fill, or no outline, brings back what filled them.
- AC-9. A gradient of two colors has the row Reverse Colors, and Gradient
  Angle has the buttons Down and Right, for 270 and 0 degrees.

## Out of this item

- The Layout tab, the More tab and the Text tab of a shape come in the next
  pull requests of the part.
- Kinds of list, their pictures and their ready styles are part 6. The
  styles drawn in their looks are part 7.
- A dial for the angle of a gradient: the mockups draw a field with two
  buttons.
- The filled outline in files of Word is B-321 (C6).

## How it is checked

- Tests of the model for AC-5 and AC-6, on lists and on both directions.
- Tests of the rows and of the drawing on a page, a sheet and a slide for
  AC-4, AC-5, AC-7 and AC-8.
- A test of the file for AC-7, and the corpus files of FMT-04 and FMT-14.
- The UI tests of the Inspector for the names of the controls.

## Assumptions

D-180 says what no reference shows: what a new outline looks like, how far
an indent goes, and the measure that another kind of spacing starts with. A
reading on the Mac settles them.

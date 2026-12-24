# B-124: the equations

Part 8 of [phase C2](../phases/C2.md). The rows of B-124 in the three
surveys say what iWork 16.0 does, and the mockups `*-format-equation-style`
and `*-format-equation-arrange` of [docs/mockups](../mockups/README.md) draw
it.

## Goal

An equation is set up in its own Style tab, with the same rows on a page, on a
sheet and on a slide.

## Acceptance criteria

- AC-1. A selected equation has the tabs Style and Arrange (mockups 210 and
  211).
- AC-2. The first group of Style is Equation, with Edit Equation, Size and
  Color. Edit Equation shows with one equation selected alone, and opens the
  window that a double click opens.
- AC-3. Size is the size of the text of the equation, in points. A new size
  changes the frame with it, and the top left corner stays.
- AC-4. Color is the color of the whole equation. A part that the LaTeX or the
  MathML gives a color of its own keeps it.
- AC-5. With several equations selected, a row shows the value that they
  share, and a new value goes to all of them.
- AC-6. The group Graphic has the stroke, the shadow, the reflection, the
  opacity, the title and the caption, and no fill. The file keeps them.
- AC-7. The context menu of an equation has Edit Equation….
- AC-8. A selected equation on a page, a sheet or a slide has two handles, one
  on each side, and keeps its proportions. One in the line of the text has a
  gray background with an outline, and no handles.

## Not in this part

The Text tab of an equation in the line of the text, its place beside the
baseline of the line, the rows of its Arrange tab, the outline that Tight
follows, and the items Replace and Remove Background wait for the reading of
iWork 16.0 on the Mac (B-295).

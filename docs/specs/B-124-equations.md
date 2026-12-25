# B-124: the equations

Part 8 of [phase C2](../phases/C2.md). The rows of B-124 in the three
surveys say what iWork 16.0 does, and the mockups `*-format-equation-style`
and `*-format-equation-arrange` of [docs/mockups](../mockups/README.md) draw
it.

## Goal

An equation is set up in its own Style tab, with the same rows on a page, on a
sheet and on a slide. One in the line of a text is part of that text, and has
the tabs of the text.

## Acceptance criteria

- AC-1. A selected equation on a page, a sheet or a slide has the tabs Style
  and Arrange (mockups 210 and 211).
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
  on each side, and keeps its proportions. One in the line of the text has the
  background of selected text, and no handles.
- AC-9. An equation in the line of a text has its own baseline on that of the
  line. The line has room for all of it, over the baseline and under it.
- AC-10. One in the line has the tabs Text and Arrange. Text has the font, the
  alignment and the spacing, and shows the format of the text at the equation.
  A new size or a new color of that text, set there, on the selected text or
  in its style, goes to the equation in the same step to undo.
- AC-11. Arrange of one in the line has only the group Wrap. Placement and
  Inline with Text can change, and the other rows are off.
- AC-12. A new equation on the page of a text document is as large as the text
  at the cursor. On a sheet it is 11 points, and on a slide 48. The text goes
  around its rectangle, with no space between them.
- AC-13. The context menu of an equation on a page, a sheet or a slide has
  Replace Image…. The image that is chosen takes the frame of the equation and
  covers it, with a mask, in one step to undo. The menu of one in the line has
  Edit Equation… with Cut, Copy, Paste and Delete.
- AC-14. With the cursor in the text of a text box or a shape, a new equation
  goes in the line of that text, at its size.

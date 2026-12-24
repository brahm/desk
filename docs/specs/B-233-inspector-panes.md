# B-233, B-232: the panes of the Inspector

Part 9 of phase C2. Reference: the approved mockups of the panes of the
objects, writer/13, 15 to 18 and 200 to 223, with the same panes in
Desk Tables and Desk Slides, and Pages 16.0 as the survey read it.

## Acceptance criteria

- AC-1. Every pane is made of the groups and rows of Libadwaita (D-065).
  The rows are written once, in `crates/desk-ui/src/rows.rs` and `rows/pane.rs`,
  and no compact row is left.
- AC-2. A number has its unit under its title. While the selected objects
  differ, it is a field with "…" that takes a new value for all of them.
- AC-3. A row that does one thing says what it does at its end, with an
  arrow, and all of it can be pressed: Edit Mask, Edit Drawing, Preview,
  Reset Rotation, Animation and the others that the mockups draw so.
- AC-4. Opacity, Reflection Opacity and Frame Thickness are sliders with
  their value in percent.
- AC-5. Only a shape and a text box have a Fill (PS-0446, PS-0494). An
  object of another kind that had one keeps it.
- AC-6. The rows of each pane fit the width of the Inspector, 332, 372 or
  404 px, in the 39 languages. A tab title that is longer than its place
  makes the Inspector wider, and is never cut short (D-080).
- AC-7. The Table group and the Chart group have a Caption switch after
  their title (PS-0512, PS-0551, D-144). It shows the line of text below the
  table or the chart, which a click edits.

## Out of this item

- The controls of the panes of text (B-296, C3), of tables (B-297, C4) and
  of charts (B-298, C5) that their mockups draw and Desk lacks.
- Original Size of a drawing, which is out of scope (D-155).

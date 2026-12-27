# B-124: arranging the objects

Part 4 of [phase C2](../phases/C2.md): the Arrange tab of the Inspector,
what an object moves with, the keys that arrange, and the guides. The rows
of B-124 in the three surveys say what iWork 16.0 does, and the mockups
`*-arrange` of [docs/mockups](../mockups/README.md) draw it.

## Goal

The Arrange tab is one component for the three apps, in
`crates/desk-ui/src/arrange_pane.rs`, with the groups and the rows of
Libadwaita that the mockups draw (D-065, B-233). What it shows follows the
kind of the objects selected and the kind of the document, never the app.

## Acceptance criteria

The Arrange tab:

- AC-1. The Arrange group has the row Order with four buttons, Bring to
  Front, Bring Forward, Send Backward and Send to Back, and the row Align,
  Distribute and Flip with its menu. The row Group has the buttons Group
  and Ungroup. Last comes the switch Locked. Each button is off when its
  command is.
- AC-2. A sound has no row Group, no size, no Rotate and no Flip. Group
  is off while a sound is among the objects selected (NS-1718).
- AC-3. A line has the group Position, with the X and Y of its start and
  its end, Rotate and Flip, and no box and no Constrain Proportions.
- AC-4. A group has no tabs: the title Group and the content of the
  Arrange tab, and at the end the group Title and Caption.
- AC-5. With every selected object locked, the pane shows the content of
  the Arrange tab alone, and only Locked is on.
- AC-6. With several objects selected, X, Y, Width, Height and Rotate show
  "…" when the values differ. A number typed there goes to each object.
  Constrain Proportions shows Different Values, with On and Off to choose.
- AC-7. Rotate and Flip are off when nothing selected can turn: tables,
  charts, image galleries, sounds and 3D objects. One of them selected
  with a shape is not turned or flipped with it.
- AC-8. The group Wrap shows where text goes around an object: the body
  text, or on a page layout page the text of the boxes. A sheet and a
  slide have no group Wrap, and only a document with body text has Inline
  with Text. The rows change every selected object. Tight and Extra Space are off in front of the
  text and behind it, and a table and a chart have no Tight.

Constrain Proportions:

- AC-9. Each object keeps its own setting, and the file keeps it. An
  image, a movie, a drawing and a 3D object start with it on, and so does
  a group with one of them inside. Any other object starts with it off. An
  equation and a 3D object always keep their proportions, and a table never
  does: their switch cannot be changed.
- AC-10. With it on, a handle keeps the proportions as it is dragged. A
  side handle does so about the middle of the side across from it.
- AC-48. A table takes a new width or height in its columns and rows, given
  with a handle, in the Arrange tab, or with the group it is in.

The order and the room between objects:

- AC-11. The order of an object is that among the objects of its page, its
  sheet or its slide. The four commands are off when they would pass no
  object there, as with every object of the page selected.
- AC-12. Distribute Objects has Evenly, which gives the objects the same
  room across and down. It needs three objects, as the other two do.

The keys and the drags:

- AC-13. Tab selects the next object of the page, the sheet or the slide,
  and Shift+Tab the one before, from back to front and around at the ends.
  The view goes to it. With several selected, Tab goes on from the one in
  front, and Shift+Tab from the one behind.
- AC-14. Ctrl+Return leaves the text of a box or a shape and selects it,
  as Escape does. Command+Return does it in iWork.
- AC-15. With Alt, a drag from a blank place selects outward from the
  point where it started.
- AC-16. A drag of a handle with Ctrl turns the object about its center,
  with Ctrl and Alt about the handle across, and with Shift too by steps
  of 45 degrees. What cannot turn is resized.
- AC-17. While Ctrl is held, the pointer over a handle is the one that
  turns, as soon as the key goes down (B-112).

The objects inside a group:

- AC-18. A double click on a group selects the object under the pointer.
  It has its handles, the group has a thin gray outline with none, and the
  pane shows the tabs of the object. The object is dragged, resized,
  turned, styled and deleted where it shows, also in a group that is
  turned or flipped, and the other objects stay where they are. The frame
  of the group follows its objects, and a group left with one object is
  that object. The text and the captions of the objects of a flipped group
  are not mirrored. A click where the group has no object goes to what is
  behind it. A double click on a locked group goes into nothing.
- AC-19. With an object of a group selected, a click selects another of
  the group, and Shift or Ctrl and a click adds one. With one outside the
  group added, the group is selected in place of its object. Tab and
  Shift+Tab go over the objects of the group. Ctrl+Return selects the
  group, and Escape selects nothing (D-154). A double click on a group
  inside the group goes into it.
- AC-20. The four order commands move the object among those of the group.
  Group makes a group inside it of two objects or more, but not of all, and
  Ungroup breaks a group inside it. A copy of the object, by Duplicate, by
  Paste or by a drag with Alt, stays in the group on a sheet and on a slide,
  in front of the others, and the group grows. In a document of pages it
  goes on the page (D-154). Locked, Break Apart, the commands that combine
  shapes and the group Wrap are those of the whole group, and are off. The
  text and the cells of such an object are edited in place as
  [B-169](B-169-text-on-every-surface.md) says.

The guides fixed on the pages (OBJ-28), under View > Guides:

- AC-21. Show Guides hides the guides of the pages and shows them again.
  Hidden, they are not drawn, an object does not snap to them and a press
  does not take them. A guide dragged out of a ruler shows them again.
- AC-22. The changes of a guide are Add Guide, Move Guide and Remove
  Guide in Undo, and an undo brings each back.
- AC-23. Clear All Guides takes the guides off the page in sight, as one
  change, and is off on a page that has none. The guides of the other
  pages and of the page template stay.
- AC-24. A guide put on a page template shows on every page that has the
  template, one added later too, in the color of Page Template Guides of
  the preferences. An object snaps to it, and it moves only in Edit Page
  Templates. Show Page Template Guides hides these guides alone.
- AC-25. In Desk Slides, Copy Guides takes the guides of the slide in
  sight and Paste Guides adds them to those of another. Copy Guides is off
  on a slide with none, and Paste Guides until guides are copied.
- AC-26. A guide follows its page when pages are added, moved and deleted
  before it, goes with a page that is deleted, and is on the copy of a
  page that is copied.

The guides that show while an object is dragged (OBJ-27, B-238), each with
its switch in the preferences:

- AC-27. While a handle resizes an upright object, the side dragged snaps
  to the edges it may meet, its middle to the middles, and both to the
  fixed guides, by the same switches as a move. An end of a line snaps in
  the same way. A turned object is resized without guides, as its sides do
  not run along the page. Ctrl pressed after the drag started turns the
  guides off.
- AC-28. With Show Guides for Relative Sizing, an object snaps to the
  width or the height of another on the page: one that is locked and a
  group count, and one inside a group or turned does not. A line with an
  arrow and a stroke at each end shows the size above each of the objects
  that have it, or at its left for a height. A corner dragged with the
  proportions kept shows a dotted line from the corner that stays, and
  stops when either size matches, with the lines of that one alone.
- AC-29. With Show Guides for Relative Spacing, an object moved between
  two others snaps to where the two spaces are the same, and beside
  others to a space that two of them have between them. The same line shows
  each of the equal spaces. A turned object counts by the box around it. The objects that
  count are those the object would meet if it went straight across or
  down. Lines count for neither the sizes nor the spaces.
  Pages 16.0 has neither of these two guides. Desk Writer keeps them, with
  their switches, as its approved mockup draws them (D-158).
- AC-30. An object inside a group snaps to the others of the group, not to
  the group.

The rulers of a sheet, of a slide and of a page layout document (INT-17,
T171, S045):

- AC-31. In Desk Tables, View > Ruler and Ctrl+R show the rulers over and
  beside the sheet, which opens without them. They count from the top left
  corner of the sheet and go as far as what is on it. A drag out of a
  ruler leaves a guide on the sheet, saved with the document, and View >
  Guides hides the guides and clears those of the sheet. The guides of a
  sheet go with it when it is moved, are on its copy when it is
  duplicated, and go when it is deleted.
- AC-32. The horizontal ruler marks the indents and the stops of the text
  being edited where that text is: the text of a box or a shape starts at
  its own left edge on the ruler. With no text being edited on a sheet, a
  slide or a page of a page layout document, and in a box that is turned,
  it marks none, and a click on it makes no stop.

What the object moves with (OBJ-01, D-148). Pages names the two choices
Stay on Page and Move with Text. What was read on the Mac on 24 December
2026 is here (D-153), and what is left to read is B-310:

- AC-33. In a word processing document the group Wrap starts with
  Placement: Stay on Page or Move with Text. It shows Different Values when
  the objects selected differ. A sheet, a slide and page layout have no
  such row. A choice leaves the object where it shows. Stay on Page also
  takes an object out of the line of the text.
- AC-34. An object that moves with the text keeps its distance from the last
  line above its top, in its column, or else from the first line of its page.
  A line that starts where the object does is beside it, not above. Its pin
  is at the end of that line. Text added before the pin or at it takes the
  object down, in the same paragraph too (D-207). Text added after it does not. On a page
  with no text, the object stays on the page (B-313, D-200).
- AC-47. An object in the line of the text belongs to the text. What floats on
  the page shows over it, and it takes no room from the text of a box that
  floats. An object inside a group does not go in the text (D-201).
- AC-35. A new object stands under the line that has the cursor, in the
  middle of the page across, and comes in sight. It moves with the text, with
  Text Wrap Automatic but for a text box and a table, and so do the copies of one
  that does. One pasted from another app of Desk does too, wherever it was
  there. One that floats again after being in the text does too.
- AC-36. An object that is moved, by a drag, a key or a value typed, stands
  where it was put, on another page too, and takes the line above it
  there. The text that goes around it does not push it away.
- AC-37. Align, Distribute, Group, the commands that combine shapes and a
  connection line take objects of several paragraphs by where they show on
  the page. Each is one step of Undo, and none when nothing moved. Objects
  joined by lines move with one paragraph, that of the topmost.
- AC-38. Lock is off for an object that moves with the text. One that a
  file has locked can be unlocked.
- AC-39. While an object that moves with the text is selected, a blue pin
  shows at the end of the last line above it, as in Pages. It does not drag
  (B-313).
- AC-40. When its paragraph goes, or joins the one before, the object moves
  with the paragraph before, or with the one after when none is before. Someone
  who deletes the whole paragraph leaves the object where it is. It then moves
  with the text that comes there.
- AC-41. While changes are tracked, a new object is in no change of place,
  an object moved is in one, and one moved back is in none.
- AC-42. Sections that are moved, copied, duplicated, captured or deleted
  take the objects that move with their text and those that stay on their
  pages, the locked ones too. The objects of the other pages go on with
  theirs. Undo brings all back (B-257).
- AC-43. With the cursor in the text of the document, a new table goes in the
  line there. The cell under its header is ready to type in. With an object
  selected, or the cursor in another text, the table goes on the page. The row
  Align, Distribute and Flip is off for a table in a line. So are X, Y and
  Rotate.
- AC-44. A click selects an object in a line of the text alone. Shift and Ctrl
  do not add it to other objects, nor other objects to it.
- AC-45. The text goes under a sound that moves with it. Its row Wrap then
  says In Front of the Text and is off. Stay on Page turns the row on (D-171).
- AC-46. A copy of an object that moves with the text is pasted by the
  object selected, 10 points across and down from it. It goes on the first
  page in sight, no higher than what is in sight and no lower than the
  foot of the page. With nothing selected, it goes in the middle of what
  is in sight. Its pin is at the last line above it there. One that stays
  on the page goes 10 points across and down from the object that is there
  (D-171, D-206).

## Out of this item

- The Connection group of a connection line, and the sides, the points and
  the styles of the shapes, are part 5 of C2
  ([B-124-shapes-and-lines.md](B-124-shapes-and-lines.md)).
- Original Size of a movie is part 7, with the other rows of a movie.
- The Rotate field has no dial. iWork draws one, and the approved mockups
  have the row of Libadwaita, which has the same values.

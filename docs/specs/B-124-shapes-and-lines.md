# B-124: the shapes and the lines

Part 5 of [phase C2](../phases/C2.md). The rows of B-124 in the three
surveys say what iWork 16.0 does, and the mockups `*-format-shape`,
`*-format-line` and `*-format-connection-arrange` of
[docs/mockups](../mockups/README.md) draw it. Each pull request of the part
adds its criteria here.

## Goal

A line can join two objects and go around them, look as those of iWork do,
and be changed in the same places in the three apps. What a shape or a
line offers follows its kind, never the app.

## Acceptance criteria

The connection lines:

- AC-1. Insert > Line and Insert > Shape have the Straight, the Curved and
  the Corner Connection Line. A straight one goes from end to end. A curved
  one goes across the page out of the object above and comes down on the
  other one, or is straight between two that are level or plumb. It bends as
  much when one of them moves. One with corners has three or four pieces,
  across and down the page, and goes around the two objects that it joins.
  It takes the room between them, along the longer of the two ways first. It
  goes around both when there is no room. It does not go around a third object. When
  an object that it joins moves, the line changes sides as it needs to.
- AC-2. With two objects selected that can be joined, a new line joins
  them, from the outline of one to that of the other, and follows them.
  With anything else selected, or nothing, it goes in the middle of the
  page by itself, to be joined by dragging its ends.
- AC-3. The Arrange tab of a connection line has the group Connection, with
  the buttons Straight, Curved and Corner and the Start Offset and the End
  Offset, and the group Position of a line (B-124-arrange AC-3). Only a
  loose end can be typed there: one joined to an object is where the object
  is. Rotate is empty and off, and Flip is off while an end is joined.
  Change Line Type makes a curve of a line with corners, and gives corners
  to any other. It is off when no connection line is selected.
- AC-4. The handle in the middle bends a curve, and makes a curve of a
  straight line. The line goes through the place where the handle is
  dropped, and the handle stays there. A line with corners goes there by the
  sides of the objects that let it, and comes back to the other object 20
  points beside them. With the handle inside one of the two objects, it goes
  through that one. When an object moves, the handle of a line with corners
  stays in its place on the page. That of a curve goes with the line. A
  curve that gets corners, and the other way around, keeps its middle.
  While an end is dragged over an object, a blue outline shows the object
  and the end goes to its edge.
- AC-5. An offset is how far from its object an end stays, on the way that
  the line leaves by. The field takes up to 32,000 points, but the end goes
  no farther than the middle of the line. It does nothing at an end that is
  joined to no object.
- AC-57. A connection line in a group follows the objects beside it in the
  group, in a copy of the group and after Ungroup too, and an ODF file keeps
  what it joins. With two objects of a group selected, a new one goes in the
  group. When the two objects that a line joins go in a group without it,
  the line lets them go: its ends stay in their middles, and Ungroup does not
  join it again.
- AC-6. An ODF file keeps the kind, the middle and the offsets. A connector
  with corners that LibreOffice wrote turns where LibreOffice drew it.

The ends and the patterns of a line:

- AC-7. A line ends in nothing or in one of ten shapes, in the order of the
  mockup: Arrow, Circle, Diamond, Open Arrow, Notched Arrow, Square, Open
  Square, Open Circle, Reversed Arrow and Bar. Each has the color of the
  line and grows with its width (D-121).
- AC-8. Insert > Line has Line, Line with Arrowhead and Line with Two
  Arrowheads. The arrowhead of the second is at the end of the line. A new
  one goes up from its start at 45 degrees. Rotate shows the angle that a
  line goes at, and an angle typed there turns it about its middle.
- AC-9. The border of an object, a line and the shape of a drop cap have ten
  patterns: Solid, Square Dots, Dashes, Long Dashes, Round Dots and the five
  brushes. An ODF file keeps the ends and the patterns. The dashes and the
  ends of LibreOffice open as the nearest of these.

The ready choices, in a button beside the row that they set:

- AC-10. The lists of patterns draw each one beside its name. Beside the
  Stroke of a line, Line Styles has the ten patterns. Start and End of the
  Line show the name of the end, and their button has the eleven, each drawn.
  The one in use has a check mark.
- AC-11. Beside the Stroke of any other object, Ready Strokes has six
  borders and No Stroke. One sets the pattern and the width in one step to
  undo, keeps the color, and takes a picture frame off (D-122).
- AC-12. Beside the Shadow of every object, Ready Shadows has six shadows
  and No Shadow (D-122).
- AC-58. A new shadow starts from the values that the menu of Pages 16.0
  gives to its kind, in black, and so does another kind (D-206). A drop
  shadow has an offset of 2 points, a blur of 5 and an opacity of 50 %. A
  contact shadow has 0, 28 and 75 %, and a curved one 1 and 100 %. All go
  straight down. Shadow Blur does not show for a curved shadow, nor Shadow Angle for
  a contact one (D-169). Each kind then keeps the values and the color last
  chosen for it, through No Shadow and in other objects, until the document
  closes (D-171).
- AC-59. A curved shadow shows under the edges that face down. Beside the
  others there is a light line, and over those that face up nothing (B-115).
  With the first values, under a square of 200 points it shows for some 11
  points at the corners, 1 or 2 in the middle and 5 at the sides (D-171).
- AC-13. Beside Fill, Ready Fills shows the fill in use, and offers three
  shades of each hue of the palette, six gradients, six textures and the
  saved fills. Under them is No Fill. It offers only the kinds of fill that
  the list has: no colors for letters, whose last button is Color Fill.
- AC-14. A ready fill takes one step to undo, and the rows under Fill show
  it, to be changed. A gradient goes from the top down. A texture is a tile
  (D-123).
- AC-15. The button with a plus keeps the fill in use for any document, and
  is off for a picture. A right click on a saved fill, or the Delete key,
  offers to delete it.

The picture frames:

- AC-16. With Picture Frame in Stroke, the row Frame shows the name of the
  frame, and its button has the fourteen, each drawn around a small picture
  over its name: Photo, Gallery, Classic, Metal, Tape, Thin, Double, Oak,
  Walnut, Linen, Stamp, Corners, Film and Rounded. Another frame keeps the
  thickness in percent.
- AC-17. A frame is drawn out from the edges of the object, as thick as the
  model says (D-124). An ODF file keeps the frame and its thickness.

The styles of an object:

- AC-18. Object Styles has a row with the name of the style of the object
  and its commands. An asterisk after the name says that the object was
  changed since it took the style.
- AC-19. Under the row are the styles of the kind, six a page and drawn in
  their look, on two pages at least. The place after the last one makes a
  style of the look of the object. The dots, a drag to the side, or the Tab
  key turn the page (D-125).
- AC-51. The right button, a long press or the Menu key on a style opens its
  menu: Apply, Redefine Style from Selection, Rename Style… and Delete
  Style. They act on that style, whichever the object has (PXV-48, D-144).

The library of shapes, in the popover of the Shape button:

- AC-20. Under Search Shapes there is a row of categories that scrolls to the
  sides, and then one list that scrolls, with a title for each category and
  six shapes a row. A click on a category takes the list to its title. The
  category at the top of the list is the one marked.
- AC-21. The Suggestions come first: the shapes of the library used last, the
  newest first, and after them those that Desk starts with, twelve in all.
  Reset goes back to these. The three apps share them.
- AC-22. Basic has the sixteen of iWork in its order, with the text box, the
  line, the line with an arrowhead and the connection line among them.
- AC-23. My Shapes is the last category, with the name of each shape under
  it, and is there only while a shape is saved. Save to My Shapes saves the
  shape at once with the name Shape, asks for another name, and then shows
  it in the library. The dialog that deletes a shape asks first.
- AC-24. The context menu of a shape has Insert, and that of a shape of My
  Shapes has Rename and Delete too. The Menu key and a long press open it.
- AC-25. A search shows one grid with no titles. The shapes with the term in
  their name come before those with it in the other words kept for them.
- AC-26. The arrow keys go from shape to shape and from category to category,
  Down leaves the search field for the first shape, and Tab leaves the list.

The shapes of the library:

- AC-27. The categories are the sixteen of iWork 16.0 in its order: Basic,
  Geometry, Objects, Animals, Nature, Food, Symbols, Education, Arts,
  Science, People, Places, Activities, Transportation, Work and Ornaments. My
  Shapes comes after them. Each has as many shapes as that of iWork or more,
  and a shape can be in more than one.
- AC-28. The pictograms come from a set under a free licence (D-127). They
  are shapes as the others: they take a fill, a border and effects, and Make
  Editable gives their points. Geometry has the solids, with a gap between
  the faces in sight.
- AC-29. A drawing shows its name in the language of the interface, and the
  search finds it by that name and by other words for it. In Esperanto and
  Occitan the names are in English (B-282).

The points of a shape:

- AC-30. Make Editable, or a double click on the border of a shape, shows
  its points in place of its frame. It does so for all the shapes selected,
  and for each part of a shape of several.
- AC-31. A point is sharp, smooth or a Bézier point (D-128). A square is a
  sharp one and a circle is on a curve, and the selected ones are red. A
  Bézier point shows its handles while it is selected. The document keeps the
  kind of each point. An oval has four points, on its diagonals (D-161).
- AC-32. A drag of the small point in the middle of a line adds a smooth
  point there. With Ctrl it adds a sharp one, and with Alt a Bézier one. A
  drag of a line beside a curve bends it, and the line on the other side of
  the curve bends with it. A line between two corners does not bend. A smooth
  point then shows its handles, because the file keeps the handles alone
  (D-161).
- AC-33. The context menu of a point has Make Sharp Point, Make Smooth
  Point, Make Bézier Point, Delete, Join, Divide Path and Close Path, each on
  only when it applies. The first three are in the Arrange menu and in
  Search Commands too.
- AC-34. Divide Path cuts the path at each selected point: a closed path
  opens there, and an open one makes two parts of the same shape. Join puts
  two selected ends together, with a line between them when they are apart,
  and leaves both smooth (D-161). Close Path joins the last point of a path
  with its first, and leaves their kinds.
- AC-35. A dark bar under the shape says what the mouse does and has Done.
  It follows the shape and stays in sight. Done, Esc, Return and a click
  away from the points end the editing.
- AC-36. Tab goes from point to point and through the shapes. The arrow keys
  move the selected points by one point, or by ten with Shift, and Delete
  removes them. After Undo, no point is selected when the shape has others.

The pen:

- AC-37. Pen, or Ctrl+Shift+Alt+P, draws point by point. A click adds a sharp
  point, and a drag a curve: a smooth point, or with Curves Default to
  Bézier a Bézier point whose handle follows the pointer (D-129). Delete
  takes the last point back.
- AC-38. A click on the first point closes the shape, which gets the blue
  fill. A double click, Return and Esc leave it open, with its line alone.
  One point makes no shape.
- AC-39. The pen on the end of an open shape starts another shape (D-161).
  A bar at the foot of the document says what a click and a drag draw, and
  after the first point how to close the shape or leave it open. It has Done.
- AC-40. Curves Default to Bézier also decides what the small point in the
  middle of a line adds, and what a double click makes of a sharp point.

The balloons, a quote bubble and a callout (D-130):

- AC-41. Three green controls show on a balloon: the corners, the point of
  the tail and the width of its base. The point goes anywhere around the
  body. The tail comes out where the line from the middle of the body to its
  point crosses the edge, as wide to both sides, and a drag widens it to 60 %
  of the body at most (D-161). The radius of the corners shows next to the
  pointer while its control is dragged.
- AC-42. The body stays where it is on the page while the tail moves, also
  when the shape is rotated. The frame goes around both. A drag is one step
  to undo.
- AC-43. With its point in the body, a balloon has no tail, and its point can
  be dragged out again.
- AC-44. The Shape group of the Inspector has Corner Radius, Tail Angle, Tail
  Length and Tail Width. An ODF file keeps them, and a balloon of an older
  file keeps its body, its point and the width of its tail.

Several objects selected (D-131):

- AC-45. A row of the Graphic group whose value the objects do not share says
  so. A list and a switch show Different Values and then their choices, a
  number is an empty field with "…", and a color shows none, with Different
  Values under its title. The rows under a list or a switch that differs do
  not show.
- AC-46. A row changes only its own part of the look of each object: a width
  typed for two lines of different colors leaves their colors. The value
  goes to every object that is not locked, also when it is that of the first
  one, as one step to undo.
- AC-47. A shape and an image together have the title Objects. Object Styles
  has the line Multiple Object Types with No styles, and there is no Fill
  (PS-3192, PS-3193). Shapes with different styles have Different Values as
  the name of the style.
- AC-48. A line selected with other shapes leaves them the Fill and the Text
  tab, which are not for the line.
- AC-49. Save to My Shapes saves each selected shape on its own, from back to
  front, with the name Shape, and shows them in the library (PS-1850). It is
  off with a line or another object among them.
- AC-50. Escape in a search field closes the popover or the dialog it is in.

The text of several objects (D-131, D-149):

- AC-55. The Text tab says what the texts of the objects do not share as the
  Graphic group does (AC-45, AC-46): the font, the typeface, the size, the
  color, the fill, the list, the spacing and the rows of Text Box. What
  counts is how each text starts. A shape with no text has no characters to
  compare.
- AC-56. Bold, Italic, Underline and Strikethrough are on when the text of
  every object has them, and a press then gives them to all. No alignment
  is on while the objects have different ones.

The scale of a picture that repeats (PS-1390, D-146, D-161):

- AC-52. A picture that fills with Tile repeats at a percent of its own size,
  from the top left corner. At 100 % each pixel is a point, as before.
- AC-53. ODF keeps the scale of the fill of an object, of a page and of
  letters. Other programs read the size on an object and on a page, and Desk
  reads the size that they give.
- AC-54. Under Image Size, Tile has the row Scale: a slider from 10 to 200 %
  and a field. It starts at 100 %. A file with another scale keeps it.
- AC-60. A balloon goes to a file of Word as a callout, and one of Word opens as a
  balloon. The body and the point of the tail stay where they are on the page, also
  when it is rotated or flipped (B-284, D-278).
- AC-62. A balloon of a file of iWork opens with its body where the file has it, and
  with its tail as wide and with the point where the file says, also when it is rotated
  or flipped (B-284).

## Out of this item

- A line with corners does not go around the other objects in its way, as
  in Pages 16.0.

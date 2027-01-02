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
  Spacing Between Lines has its measure, in lines or in points. The kinds
  in points keep the points of each other, and Lines counts a line as 1.2
  times the size of the font, in whole points (D-206).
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

The Layout tab (mockups writer/11 and writer/404, tables/25 and slides/12):

- AC-10. Indents has First Line, Left and Right. Tab Stops has the row Add Tab Stop, Default Tabs and Decimal
  Character, and a row for each stop, which opens its position, its
  alignment, its leader and the button that removes it.
- AC-11. Decimal Character is one for all the stops of the paragraph, and is
  off while there are none. A stop added takes it.
- AC-12. With Equal Column Width off, Column 1, Gap 1, Column 2 and the others
  have a row each, in place of Gap Between Columns.
- AC-13. Border has None and the kinds of line. A line chosen comes above
  first, as the guide of Pages 16.0 says. Sides, Line Color, Line Width,
  Offset and Rounded Corners show with a line, and stay after the last side
  goes off, so that another can be chosen.
- AC-14. Above, Below, Left and Right are each on or off. Around is the four of
  them, and its button alone is pressed then. A line on the left or on the
  right stands out of the column by the offset. Lines that meet are drawn as
  one, and the background goes up to them. Text in a box, in a shape, in a
  header, in a caption and in a note has them as the body has.
- AC-15. Rounded Corners is on with a border around only. It rounds the
  corners of the line and of the background, with a radius as large as the
  offset of the border (D-206).
- AC-16. A document keeps the sides and the corners, and so do the files of
  ODF. A file of Word keeps the sides.

The More tab, which a document of Desk Writer alone has (mockup writer/12):

- AC-17. Pagination and Breaks has a switch for Keep Lines on the Same Page,
  Keep with Next Paragraph, Start Paragraph on a New Page, and Prevent Widow
  and Orphan Lines. Each sets the paragraphs of the selection and can be
  undone.
- AC-18. Following Paragraph has the paragraph styles, after Same Style. The
  one chosen is that of the paragraph that Return starts after one of the
  style at the cursor.
- AC-19. The text of a sheet and of a slide has the tabs Style and Layout
  (mockups tables/24, tables/25, slides/11 and slides/12).

The Text tab of a shape and of a text box, and their columns (mockups
writer/14, tables/19 and slides/14):

- AC-20. The text of a box goes through its columns, on a page, a sheet and
  a slide. They are as wide as each other, or each has its own width and
  gap. A box that gets wider or narrower keeps the part of each column.
- AC-21. The text of a shape goes through its columns too, each inside the
  outline of the shape. What does not fit in the last one does not show.
- AC-22. A column break in the text of a box or of a shape goes on in the
  next column. In the last column it changes nothing. The command is in the
  Insert menu of Desk Writer and in the command search of the three apps.
- AC-23. While the text of a box is edited, the Layout tab has its columns
  and its Inside Margin. In a thread they are those of the box that has the
  cursor.
- AC-24. With objects selected, the Text tab has the paragraph style, the
  character style and the list of their text. Update, Revert, a new style
  and the commands of lists act on that text, and not on the text of the page.
- AC-25. With text selected, each row of the Text tab says when the parts of
  that text do not share its value, as it does for several objects. Bold,
  Italic, Underline and Strikethrough are on when all the text has them, and
  no alignment is on while the paragraphs differ. A part that is not selected
  does not count.
- AC-26. A value chosen or typed there goes to all the selected text in one
  step to undo, also when it is the value that the start has. The rows of an
  outline, a shadow, a border and a drop cap change their own part of each one
  there is. The switch gives those of the start to the text that has none.
- AC-27. The keys and the buttons of Bold, Italic, Underline, Strikethrough
  and the alignments change the cells selected in a table, in one step to
  undo. A mark is on when all of them have it. Ctrl+Alt+U, or Auto-Align Table
  Cell in Search Commands, aligns them by what they hold. It does nothing
  outside a table. The rows of the Text tab say when the cells do not share a
  value, and a value chosen there goes to all of them. Cells hidden under
  merged ones do not count.
- AC-28. Text typed or pasted over a selection has the style, the font and
  the color of the first letter it replaces. A link replaced whole goes.
  Text typed after the mark of a note is not raised.
- AC-29. A new document has the list styles None, Bullet, Big Bullet, Dash,
  Image, Numbered, Lettered, Harvard and Note Taking. The row List Style
  names the one in use, with an asterisk when the items changed over it, and
  opens the list of them, each with its label. A check marks the one in use.
  The + makes a style from the selection, and the arrow of each opens Redefine
  from Selection, Clear Override, Rename, Delete and Shortcut. Clear Override
  is off when there is nothing to clear.
- AC-30. The row Kind has No Bullets, Text Bullets, Image Bullets and Numbers,
  and only the rows of that kind show, in the order of the mockups.
- AC-31. A kind changes the items over their list style, and gives the ready
  style of the kind to text with no list. No Bullets keeps the text where it
  is, takes no number, and the next item goes on with the numbers.
  Each item takes the label of its own level. Items that differ show Different
  Values in the rows they do not share, and the value chosen goes to all: a
  kind brings the text with no list into the list of the first item.
- AC-32. Text with no list has the two indents of a list, and stays in no list
  when they are set.
- AC-33. Ready Bullets has twelve characters, and the field beside it takes any
  text. Ready Images has sixty pictures of Desk's own, and Choose Image takes
  one of the user.
- AC-34. Tiered Numbers is a switch, which shows the numbers of the levels
  above. It comes back with the file also on the first level, where there is
  none above.
- AC-35. Typing "1. ", "- ", "A. " and the like starts a list with the ready
  style of its kind. Return, a second Return, Tab, Shift+Tab, the indent
  buttons and a drag of the label work in the text of a page, a box, a shape,
  a sheet and a slide.
- AC-36. A list in a box, a shape, a title, a caption, a header or a footer
  comes back from ODT, ODS and ODP as it was, and the lists that other
  programs write there are read. In Word files, a web page and an EPUB, an
  item with no label is a paragraph with its indents.
- AC-86. LibreOffice shows the numbers and the bullets of the lists in the boxes
  and the cells of slides. Two list styles with the same levels stay
  two.
- AC-37. The button of the paragraph style opens the styles of the document,
  each with its name in its own look: font, weight, slant, lines, capitals and
  color, at a size from 9 to 18 points. Black takes the color of the
  interface, and a letter that is nearly white stands on a gray. The style in
  use is highlighted. The + makes a style from the selection, and the arrow of
  each opens Redefine from Selection, Clear Override, Rename, Delete and
  Shortcut.
- AC-38. A style that the selection changed has an asterisk after its name, on
  the button and in the list, where Update stands beside it. The names of the
  character styles do the same, and None has the asterisk when the text was
  changed with no character style.
- AC-39. The button of the character style opens None and the character styles
  by name, in the same way, with a check on the one in use.
- AC-40. A new spreadsheet and a new presentation start with paragraph styles
  too, and every new document starts with the character styles Emphasis,
  Italic, Link, Red Bold, Strikethrough, Underline and White.
- AC-41. The styles that Desk makes show their names in the language of the
  user, wherever the interface lists them. The file keeps them in English. No
  two styles of a kind show one name.
- AC-42. The styles and their commands act on the text of a page, a sheet and
  a slide: on the words selected, and on all the text of the objects selected.
  Ctrl+1 to Ctrl+8 do so too.
- AC-43. Copy Style (Ctrl+Alt+C) and Paste Style (Ctrl+Alt+V) are one pair for
  the text, the objects, the cells and the charts. Copy Style is on in text,
  with cells selected and with one object, and off for a group, a whole table,
  an equation, an image gallery and several objects. Paste Style is on when
  what was copied fits what is selected, in this document or another one.
- AC-44. Paste Style over a part of a paragraph changes its letters alone. With
  the cursor or over whole paragraphs it changes the paragraph too. On the
  objects selected it changes all their text.
- AC-45. The style of an object goes to each object selected, in one step. A
  line, a picture and a movie take no fill, and a line keeps its ends. A shape
  with text takes the look of the text, its inset and its place too. The text
  being edited takes the look of the text of the object (D-207).
- AC-46. The style of a cell goes to the cells selected: the fill, the text,
  the alignment and the borders, and not the number format. A chart takes that
  of a chart, and a whole table that of the buttons of the Table tab.
- AC-47. A movie has six styles in a new document, with the commands of the
  styles of the other objects, and a new movie takes the first. A sound has
  none. The file keeps them, and a file with none takes those of a new
  document.
- AC-48. A style made or updated from a shape or a text box with text keeps the
  room around the text, its place, its paragraph style and the formatting of
  its first letters. A click on the style gives them to all the text of the
  object. A list, a link, a comment and a tracked change of the text stay.
  The styles of a new document set the text plain (D-207).
- AC-49. Apply Shape Style Only, in the menu of the style, and Alt with a click
  on it give the look and leave the text as it is. The style of the object then
  has its asterisk.
- AC-50. A style updated goes to the text of the objects of the style whose
  text was all as it said. One with a word formatted by hand keeps its text.
  The first text typed in a shape is set as its style says.
- AC-51. Set as Default Text Box Appearance is on while the text of a box or of
  a shape is edited, takes the look and the text of that object, and leaves the
  cursor where it was.
- AC-52. A drag of a sample moves it before or after another, and Alt with the
  left or the right arrow moves the one with the focus by a place. The file
  keeps the order. The default of the kind stays the same.
- AC-53. Create Style from Image, in the menu of a style of a shape or a text
  box, makes a style like it with the main color of an image, the last of
  the samples. An image dropped on the sample does the same. The color fills
  the style, or is that of its line when it has a line alone (D-207). The
  object selected stays as it is.
- AC-54. The button at the foot of the Styles page has Show Only Styles in Use
  in its menu. It leaves the styles that some text of the document has. The text
  may be in the body, a header, a footer, a note, an object or a caption. A list
  style is also in use when the style of a paragraph gives it. The styles at the
  cursor stay in the lists.
- AC-55. Auto-Correction has a switch for the smart quotes and another for the
  smart dashes. One that was off for both stays off for both. Double Quotes and
  Single Quotes have the eight styles of Pages 16.0 each, in its order: the six of
  before, the pair with spaces inside, « abc », and the straight ones (D-207).
- AC-56. Make Links of Phone Numbers, off at the start, links a phone number when
  a space or Return is typed after it, in the text and in a cell. A number with
  "+" has 8 to 15 digits. One with no "+" has 7 to 13 digits, and its area code is
  between parentheses, or it ends in four digits after a group of three to five,
  or it starts with zero and goes in pairs. Dates, ranges of years and amounts do
  not link. A number typed on after a space links whole.
- AC-57. Apply Link Style, on at the start, gives text that becomes a link the
  character style Link, typed or by Add Link. A document with no such style gets
  it. The text typed after the link does not take the style, and Remove Link takes
  it away. A link there already keeps its look.
- AC-58. The link of a file of LibreOffice keeps its character style.

Spelling and Grammar (T177, S161), as in mockup 417:

- AC-59. Spelling and Grammar is a page of the sidebar in the three apps. It shows
  the mistake selected, or the next one, with what is wrong, the correction in a
  field, the guesses with a mark on the one chosen, and Change, Find Next, Guess,
  Ignore, Learn and Forget. Guess lists the guesses for the word in the field.
- AC-60. Language has Automatic and the dictionaries of the system. A language
  chosen there checks every text, and the marks in the document follow it. Check
  Grammar is the setting Check Grammar While Typing.
- AC-61. The page finds and changes the words of a page, a sheet and a slide.

Corrections of typing (S162), as in mockup 415:

- AC-62. The context menu of a word that typing corrected starts with Change Back
  to and Never Correct, each with what was typed. The first puts it back, in one
  step to undo, and typing leaves that spelling as it is in every document, with
  its mark of a mistake, until a correction is chosen for it. The second puts it
  back and learns the word (D-207).

Language and Region (T149), as in mockup 416:

- AC-63. Language has System and 48 languages, with a search. They include the
  ten that Pages lists and Desk did not have: Arabic, Danish, Finnish, Japanese,
  Malay, Thai, Turkish, Vietnamese, and Chinese in its two scripts.
- AC-64. The regions of the language come first, with a mark on the one chosen,
  and then the other regions by continent. Another language keeps the region
  chosen, at the top when it is not one of its own (D-207). With System they are
  off.
- AC-65. An example shows the date and the time, a number and an amount, and
  follows the language and the region at once.
- AC-66. A date typed on a page, a sheet and a slide is written in the language
  and region chosen. The files of the three apps keep them, with the script of
  the language when it has more than one.

Phonetic Guide (PXV-39, NXVI-64, KXVI-27), as in mockup 414:

- AC-67. Phonetic Guide opens a popover on the text selected, from its context
  menu and from Search Commands. Text with no guide takes the first suggestion
  at once.
- AC-68. The popover lists the readings in hiragana, katakana, Latin letters and
  zhuyin, with a mark on the one in the field. A click takes another one, and the
  field takes a text of one's own.
- AC-69. What the popover does is one step to undo. Remove Phonetic Guide takes the
  guide away and closes it.
- AC-70. The guide goes over the text of a page, a sheet and a slide.

Vertical Text (PXV-41, NXVI-63, KXVI-26), as the Text Box group of the mockups
draws it:

- AC-71. The switch in the Text tab of a text box or a shape runs its text from
  top to bottom, its lines from the right to the left. Chinese, Japanese and
  Korean letters stand upright, and Latin letters lie on their side.
- AC-72. A box as tall as its text stands on its side when the switch goes on,
  and from then on its width follows the text. Its columns share its height, and
  linked boxes take the way of the first one.
- AC-73. The cursor lies across the line. Down and Up go along it, Left goes to
  the next line and Right to the one before. A click, the selection, the spelling
  marks and the invisible characters follow the lines.
- AC-74. AC-71 to AC-73 hold on a page, a sheet and a slide. A PDF has the links
  where the letters show.
- AC-75. The files of the three apps keep it so that LibreOffice shows it too, and
  so do files of Word, for text in one column.

The keys and the submenus of the text (FMT-05, FMT-06, FMT-10, FMT-18, TXT-08,
PXV-43, NXVI-63), as mockup 415 draws them:

- AC-76. The context menu of text has Font with Bigger and Smaller, Character
  Spacing, Baseline and Transformations, and Never Hyphenate follows Look Up and
  Phonetic Guide. Search Commands has every item too.
- AC-77. Bigger and Smaller go by one point from the size that each part of the
  selection has. Tighten, Loosen, Raise and Lower do so with the spacing and the
  height. Superscript and Subscript go away when they are given again. In cells
  Bigger and Smaller work, and the others are off.
- AC-78. Ctrl+[ and Ctrl+] change the indent while text is written, and order the
  objects while one is selected. Ctrl+Shift+Space types a nonbreaking space, in a
  cell too. Ctrl+Alt+| justifies.
- AC-79. Make Characters Full Width and Half Width change letters, digits, signs,
  spaces and katakana. Each is off when the selection has nothing to change.
  The same text stays selected, in each piece of the selection.
- AC-80. In Screen View the keys of the zoom go through the sizes of Text Size.

The order of the columns and the last rows of the surveys (PXV-60, B-327):

- AC-81. Reverse Column Order puts the first column at the right, on a page, in a
  box and in a shape, and back. The ruler and its edges follow. The files keep it.
- AC-82. With a shape selected, the commands of the letters, the alignment and the
  indents are on. While its text is written, so are the breaks and the fields.
- AC-83. In vertical text the buttons of the alignment show lines from top to
  bottom.

The numbers and the sizes of East Asia (PXV-45, PXV-46):

- AC-84. Number Format ends with the sequences of Chinese, Japanese and Korean. The
  files of ODF and Word keep them, by the names that LibreOffice and Word give
  them. A number that a sequence cannot write shows in digits.
- AC-85. With the region China mainland in the system, the list Size of Fonts starts
  with the sixteen sizes of the standard of China, by their names.
- AC-86. A file of Word keeps the line around letters: its color, its width, its
  dashes and whether the letters are filled. There a line in the color of the text
  has that color as its own, and the line of a brush is solid (B-321).
- AC-87. A file keeps how clear each color of a gradient of two colors is, in letters,
  shapes and pages.
- AC-88. A file of Word keeps the gradient that fills letters: its colors, how clear
  they are, its angle or its center. Word has at most ten colors in it, and lays it
  over the text and never over the whole page. A picture that fills letters goes
  there as the color of the text (B-370).

## Out of this item

- The rest of the text of a cell, which needs rich text there. B-324 (C4) had
  its fonts, styles, fills and spacing, and B-323 (C4) the layout of its
  paragraphs.
- The spelling and the phonetic guide of the text of a cell, which are in
  [B-317-text-of-cells](B-317-text-of-cells.md).
- Vertical text of a box in files of iWork is B-328 (C6).
- Rotate to Horizontal shows off until vertical text has it, B-100 (X1).
- A dial for the angle of a gradient: the mockups draw a field with two
  buttons.

## How it is checked

- Tests of the model for AC-5 and AC-6, on lists and on both directions.
- Tests of the rows and of the drawing on a page, a sheet and a slide for
  AC-4, AC-5, AC-7, AC-8, AC-11, AC-13 to AC-15, AC-20 to AC-28, AC-35, AC-37
  to AC-39, AC-42 to AC-53 and AC-55 to AC-57 and AC-59 to AC-62
  and AC-66 to AC-74, AC-77, AC-78, AC-81, AC-83 and AC-85, and on a page for AC-12, AC-17, AC-18
  and AC-29 to AC-34.
- Tests of the model for AC-40, AC-44, AC-79 and AC-84, and of the names for AC-41.
- Tests of the menus for AC-76, and of a window for AC-80 and AC-82.
- Tests of the layout for AC-21, in an oval, and of the layout and the drawing
  for AC-71 and AC-72.
- A test of the Styles page for AC-54, and of the dialog for AC-63 to AC-65.
- Tests of the file for AC-7, AC-16, AC-20, AC-36, AC-47, AC-48, AC-52, AC-58,
  AC-66, AC-75, AC-81 and AC-84, and the corpus files of
  FMT-04 and FMT-14.
- The UI tests of the Inspector for the names of the controls.

## Assumptions

D-180 says what no reference shows: what a new outline looks like, how far
an indent goes, and the measure that another kind of spacing starts with. D-181
says it for the Layout tab, D-182 for the columns of a box, D-183
for a selection with several values, D-184 for text typed over other text,
D-185 for lists, D-186 for the ready styles and their names, D-192 for the
quotes of the lists and for what reads as a phone number, D-193 for the
language to check by and Never Correct, D-194 for the regions of a language,
D-195 for the readings of the phonetic guide, D-196 for the frame and the
thread of a box with vertical text, D-197 for how far each command of the
letters goes, D-198 for the order of the columns, and D-199 for the sequences
of the numbers of East Asia. A reading on the Mac settles them.

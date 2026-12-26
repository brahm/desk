# B-169: text on every surface

Part 4 of [phase C3](../phases/C3.md): what a user does with text works
the same in a text box, a shape and a cell, on a page, a sheet and a
slide. Rows T093, T132, T147, T154, T173, S063, S076, S163 and S202 of the
inventory, and the backlog rows B-169, B-235 and B-277.

Each pull request of the part adds here the criteria of what it builds,
before the code: first the text inside a group, then the links, Find and
Replace, and the keys and menus.

## The text of an object inside a group (B-277)

The reference is the reading of Pages and Keynote 16.0 of 24 December
2026, and [B-124-arrange](B-124-arrange.md) for the group itself.

- AC-1. A double click on an object inside a group selects it, and a
  double click on a text box or a shape then puts the cursor in its text,
  where the click was. Return on the object selected does the same.
- AC-2. The text is typed, selected, formatted and undone as that of an
  object outside a group. It shows where the group shows it, whatever the
  turn and the flips of the group and of the object.
- AC-3. Escape, or Ctrl+Return, leaves the text and selects the object,
  still inside the group. A press on another object of the group leaves the
  text and selects that object.
- AC-4. An object that shows turned, by itself or with its group, stays
  turned while its text is typed in. The cursor, the selection and the marks
  of the text turn with it, the marks on paper too, and a click finds the
  letter under it (D-243).
- AC-5. The searches, the spelling and the ruler reach the text of the
  objects inside groups.
- AC-6. In a word processing document, Tab on an object with text inside a
  group goes into its text, as in Pages 16.0. Elsewhere, and with Shift,
  Tab goes to another object of the group, as in Keynote 16.0.
- AC-7. A click on a table selected inside a group selects its cells, and
  a double click edits one. A table in a turned group is only selected as
  an object.

## Links to sheets and slides (T154, S202)

The reference is the popover of the link of Numbers 16.0 (NS-1734 to
NS-1740), read on 17 December 2026, the Add Link menu of Keynote 16.0
(KS-0178 to KS-0183), and the
[guide of Keynote](https://support.apple.com/guide/keynote/add-links-tan1e9acbc5/mac).

- AC-8. Link To offers the kinds that the document has, in their order:
  Webpage, Email Message, Phone Number and Sheet in a spreadsheet; Slide,
  Webpage, Email Message and Phone Number in a presentation. A text
  document keeps its six kinds. A new link is to a web page, and in a
  presentation to the next slide, the first kind of its menu.
- AC-9. Sheet lists the sheets by their names, and choosing one links at
  once. The link follows the sheet when it is renamed, moved, or when
  others come and go, and goes away with it. A saved spreadsheet keeps it
  as the standard address of the sheet, which LibreOffice follows.
- AC-10. Slide lists Next Slide, Previous Slide, First Slide, Last Slide,
  Last Slide Viewed and Exit Slideshow, and then each slide by its number.
  A link to a slide by its number follows the slide as AC-9 says. On an
  object, a saved presentation keeps the link as the standard action of a
  click.
- AC-11. Follow Link, and a click on a link of the text, show the sheet or
  the slide. The next and the previous slide count from the one in sight.
  Last Slide Viewed and Exit Slideshow belong to the slideshow (S4), and
  ring the bell while the document is edited, as does a place that is not
  there. The tooltip of the link names the place.
- AC-12. A link that the document does not offer, as a bookmark in a
  spreadsheet, shows its address and stays as it is until it is changed.
- AC-13. Add Link, in the Insert menu, the context menus and with Ctrl+K,
  links the selected text or objects and opens the popover of the link
  beside them, with the cursor in the address or on the list of places.
  Where there is a link, Ctrl+K and Edit Link open the same popover, and
  Remove Link takes the link away. The context menu has these two in the
  place of Add Link. The popover starts with Display, the text of a link of
  the text, and changing it keeps the link and the format. Escape closes
  the popover, and the keys go back to the document.
- AC-14. Add Link is off with only a cursor in the text, and over text
  with a merge field.

- AC-36. An object with a link has a badge, a round arrow inside its lower
  right corner, in the place where Numbers 16.0 has it (NS-1734) and as
  mockup 249 of the Writer draws it. It turns with the object, and an object
  inside a group has it too. A click on it selects the object and opens the
  popover of the link. The badge is no part of the document: print, PDF and
  the files do not have it, and it hides while the object is dragged.

A click on a link of the text opens it, and does not open the popover that
iWork opens first (D-030).

## Links in cells (T093)

The reference is the Add Link command of Numbers 16.0 (NS-0218) and
[its guide](https://support.apple.com/guide/numbers/tan1e9acbc5/mac), with
the assumed decision D-174. They hold in the tables of the three apps.

- AC-15. With cells selected, Ctrl+K and Add Link link all the text of
  each one that holds text. The popover opens at the first. Cells with a
  number, a formula or nothing do not link, and the command is off when
  the selection has only those. The popover changes and removes the links
  of all the selected cells, and Display shows for one cell alone.
- AC-16. An email or web address typed alone in a cell becomes a link,
  while the setting for the text is on. Editing the text of a cell keeps
  its link. Typing over the text, or clearing the cell, takes it away. A
  copy made by Autofill links too, and merged cells link where the first
  of their links goes.
- AC-17. A click on the text of a link follows it and selects the cell. A
  click beside the text only selects the cell. The pointer and the tooltip
  are those of a link of the text.
- AC-18. ODF, Word and EPUB files keep the link around the text of the
  cell. A link to a sheet follows the sheet, as AC-9 says. Of a cell with
  several links, written by another program, Desk keeps the first, over all
  of the text (B-317).

## Find and Replace (T173, S163)

The reference is the guides of
[Numbers](https://support.apple.com/guide/numbers/tan71c6a7a38/mac),
[Keynote](https://support.apple.com/guide/keynote/tan9e2c0593f/mac) and
[Pages](https://support.apple.com/guide/pages/tan72486d0d/mac), read on
24 December 2026, with the assumed decision D-175.

- AC-19. Find, Replace, Find Next, Find Previous, Use Selection for Find,
  Use Selection for Replace and the Search Results are in the three apps,
  with the same keys. A search goes through all the sheets, slides or
  pages, skipped slides too: the text, the headers and notes, the text
  boxes, shapes and captions, inside groups too, then the cells of the
  tables, the presenter notes and the comments with their replies.
- AC-20. A cell matches by the text that it shows, so the result of a
  formula is found and the formula is not. Each piece counts, also when a
  cell has several.
- AC-21. Find Next goes from one to the next in the order of the sheets,
  slides or pages, and goes round. It starts at the selection, or at the
  sheet or the slide in use with nothing selected. It selects the text or
  the cell, and shows its sheet or slide. In the presenter notes it opens
  the notes with the text selected, and a comment shows in the sidebar.
  The keyboard stays in the field.
- AC-22. Replace changes the piece selected, and Replace All all of them
  in one step to undo. What is left of the text in a cell is read again,
  as if it were typed, and the cell keeps its link. Replace passes over
  a cell with a formula, a number or a date that shows less than it has,
  such as 3.14159 with two decimals, a locked object and a comment, and
  the count of Replace All leaves them out.
- AC-37. A search goes through the titles that a chart shows too: its own and those
  of its axes. A match selects the chart. A title with nothing left in it goes off.
- AC-23. Use Selection for Find and for Replace take the selected text, or
  what the selected cell shows. Jump to Selection scrolls to the text, the
  object or the cell that is selected.
- AC-24. The bar is that of mockups 70 and 71. The count says which match
  is selected and how many there are, "2 of 7", or how many there are when
  none is, "7 found". The menu of the gear has Find, Find & Replace, Match
  Case, Whole Words, Insert Tab, Insert Line Break and Show All Results in
  the Sidebar. The magnifier opens the last ten searches, with Clear Recent
  Searches at the end, and the context menu of the field has them too.
- AC-25. The Search Results are those of mockups 53 and 54. They open with
  the search of the bar. Each page, sheet or slide with a match heads its
  own. A row has the words around the match, and under them what comes
  next in the text, or the cell, the presenter notes or the comment that
  the match is in. A search with no match says No Results.
- AC-26. A new object takes the keyboard, so what is typed next goes in it
  and not in the field that had the keyboard, such as the presenter notes.

### Keys, fields and special characters (T147, S063, S076, B-235)

- AC-27. The keys of the text do the same in an object on a page, a sheet
  and a slide. They move the cursor, select and delete. So do a drag, a
  double click, a triple click, and Shift with a click. Ctrl with a drag
  or a double click adds a piece of text to the selection. A format goes
  to all the pieces.
- AC-28. Special Characters types in the text with the cursor, or in the
  selected cell. With an object or nothing selected, it types nowhere.
- AC-29. A text of the three surfaces takes four fields: the page number,
  the number of pages, the date and the name of the file. The first two
  are those of its page, sheet or slide. This holds in a title, in a
  caption and inside a group too. A cell has no fields. The date and the
  name of the file go in it as text, and the two of the pages are off
  (D-177).

### A text box as tall as its text (T132, B-319)

- AC-30. On a sheet and on a slide, a new text box is as tall as its text.
  Typing, a format and another width change the height in the same step of
  the history, so Undo takes back both. Its left side stays where it is, and its
  top on a sheet or its middle on a slide, for a turned box too. A box inside a
  group does the same (D-178, D-208).
- AC-30a. A new box of a sheet or a slide is as wide as its longest line too. Its
  lines break at 500 points on a sheet and at the width of the slide on a slide.
  The left side stays, or the middle or the right for text aligned there. A
  width set by a handle or in the Arrange tab stays, and the text no longer
  changes it (D-208).
- AC-31. Such a box has two handles, on the left and on the right, and
  Height is off in the Arrange tab.
- AC-32. A text box of a page, a shape, a placeholder, a box of several
  columns and boxes linked to each other keep their height and their eight
  handles.
- AC-33. ODF keeps this as `draw:auto-grow-height` and `draw:auto-grow-width`. A file opens with the
  heights that it has, until the text of a box takes another height.

### Links in a PDF (W173, T154, S202, B-315)

- AC-34. The PDF of the three apps keeps the links of the text of the body,
  the headers, the footers, the notes, the boxes, the shapes, the titles,
  the captions and the cells. It keeps those of the objects themselves too,
  inside a group and turned with it. Each link is over what shows it, and
  the link of a text is over that of its object.
- AC-35. A link to a page, a sheet or a slide goes to the top of its page
  in the PDF. Next, Previous, First and Last Slide go to the slide that
  they have from their own. A link that only the slideshow follows is left
  out (D-179).

## Not known

How iWork 16.0 shows the text of a turned object while it is edited, and
the cells of a table in a turned group, was not read. Both are on the list
of the next reading on the Mac, with the places that the Slide link of
Keynote 16.0 lists: whether it still has Last Slide Viewed and Exit
Slideshow, which Keynote '09 has (B-160, D-173).

What Add Link does in Numbers 16.0 with a whole cell selected, and what a
click on a link in a cell does there, were not read either (D-174).

The title of a chart, which mockup 53 lists, comes with the text of
charts (B-318, C5).

The guides do not say whether Replace changes a comment. Whether the name
of a table is found, and in which order iWork 16.0 goes through the objects
of a page, were not read (D-175).

What Page Number shows in a text box of Numbers 16.0, and whether it is on
in a cell, were not read (D-177).

What iWork 16.0 writes in a PDF for a link to a sheet or a slide was not
read (D-179).

Keynote '09 made a new text box wider while it was typed in, up to the edge
of the slide (KTXT-05). Whether iWork 16.0 does so was not read, nor what
Pages 16.0 does with the height of a text box, nor whether a side handle
changes the size of the text in Numbers 16.0 (D-178).

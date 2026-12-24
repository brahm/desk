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
- AC-4. An object that shows turned stands upright while its text is
  typed in, so that the cursor, the selection and the text are in the same
  place, and turns back when the cursor leaves. The document keeps its
  turn all the time, and what is printed or saved in the meantime shows
  it. The same goes for one turned by itself (D-172).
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

A click on a link opens it, and does not open the popover that iWork opens
first (D-030). An object with a link has no badge on the page, which no
approved mockup draws.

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

## Not known

How iWork 16.0 shows the text of a turned object while it is edited, and
the cells of a table in a turned group, was not read. Both are on the list
of the next reading on the Mac, with the places that the Slide link of
Keynote 16.0 lists: whether it still has Last Slide Viewed and Exit
Slideshow, which Keynote '09 has (B-160, D-173).

What Add Link does in Numbers 16.0 with a whole cell selected, and what a
click on a link in a cell does there, were not read either (D-174).

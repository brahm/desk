# B-317: rich text in the cells of a table

Part 4 of [phase C4](../phases/C4.md): the text of a cell takes all that
a text box takes, in the three apps. Rows T082, T083, T093, T139, T140,
T148, T177 and S125 of the inventory, and the backlog rows B-317, B-323,
B-324, B-325 and B-326.

The reference is Numbers 16.0, by the readings of 24 and 25 December 2026
and its guide, and [B-125-text-panes](B-125-text-panes.md) for what each
control does. The pictures are `docs/mockups/tables/12` and those of the
Text tab in `docs/mockups/panes` (D-205).

## What a cell holds

- AC-1. The text of a cell is plain, or it is paragraphs with looks of
  their own. A text whose every letter looks as the cell stays plain, so
  a table without formatted text costs what it cost.
- AC-2. A cell has a look: a paragraph style, and what is set over it for
  its paragraphs and its letters. Text of a cell with no look of its own
  takes that of the cell, and what the cell leaves open comes from its
  area of the table.
- AC-3. The value of a cell with formatted text is its text. A formula,
  a sort, a search and a copy as plain text read it as before, with a line
  feed between paragraphs. A cell with a digit in a color of its own is text, as
  in Numbers. A formula changes when the cursor leaves the cell it reads.
- AC-4. Merged cells keep the look of each part, with a tab between two cells side
  by side and a line break between two rows, as Pages has it (W131). A sort, a drag, a copy
  and a fill carry the paragraphs with the cell.

## Drawing and files

- AC-5. A cell draws its paragraphs as a text box does: lists, tabs,
  borders, background, columns of the direction of the text, fields and
  the phonetic guide. A row that fits its content is as tall as they are.
- AC-6. A file of ODF keeps the paragraphs and the look, and LibreOffice
  shows them the same. A document of Desk made before this opens as it
  was.
- AC-7. A Word file, an EPUB, an HTML copy and a PDF keep what the text
  of a page keeps in them. A cell in a Word file with several links opens
  with all of them.

## Typing in a cell

- AC-8. A double click or a typed letter puts the cursor in the text of
  the cell itself, drawn in its look, at its place in the table. The cell
  grows down while the text wraps.
- AC-9. Every key, menu and control of the text of a box works on the text
  selected in the cell: looks of letters, paragraphs, lists, links, page
  number, special characters, find, copy and paste.
- AC-10. Tab goes to the next cell, and Shift+Tab to the one before. On a
  sheet Return goes to the cell below and Shift+Return to the one above, as in
  Numbers 16.0. On a page and on a slide Return starts a new paragraph in the
  cell and Shift+Return a new line, as in Pages and Keynote 16.0. Return Moves
  to Next Cell, in the Table tab, changes that for a table. Ctrl+Return leaves
  the text and selects the cell. Alt+Return and Shift+Ctrl+Return start a new
  paragraph in the cell in the three apps, and Alt+Tab, which GNOME takes, has Ctrl+Tab in its place for a tab in the text.
  After a double click the arrows stay in the text; after a letter typed over
  the cell they leave it. Escape leaves the text as it was before.
- AC-11. A text that reads as a number, a date or a duration becomes one
  when the cursor leaves the cell, by the format of the cell. A text that
  starts with `=` becomes a formula.
- AC-12. Undo while the cursor is in the cell takes back what was typed
  in it, and after it, the whole visit.
- AC-22. While a cell is edited, the Format pane is that of its table and the
  Text tab acts on the text. The cell has a frame. A change by the Table, Cell
  or Arrange tab keeps what was typed, ends the edit and selects the cell
  (D-211).

## Formatting whole cells

- AC-13. With cells selected, each control of the Text tab changes the
  look of the cells, and that of the letters inside that had one of their
  own for the same thing. A cell with part of its text in bold shows Bold
  as a mix, as a text box does. A paragraph style sets the whole look of the
  cell, its alignment too. The tab is that of the mockup, with the effects
  of letters in Advanced Options (D-210). Inside Margin is the room around
  the text of each cell; a cell that sets none has that of its table.
- AC-14. With the whole table selected, the Text tab changes every cell
  (B-324).
- AC-15. The keys of bold, italic and the others, the commands Fonts… and
  Colors…, the paragraph and character styles, Copy Style and Paste Style
  act on the cells selected.
- AC-16. Add Link and Page Number are off with cells selected, and act on
  the text while a cell is edited, as in Numbers 16.0. A cell of an older
  document whose whole text is a link keeps it.

## Lists, spelling and the phonetic guide

- AC-17. A cell takes lists, by the same controls, and by typing `1.` and
  a space when lists are detected. The controls of lists show while the text of a
  cell is edited, and not for whole cells.
- AC-18. The spelling and the grammar look at the text of cells: the marks
  under the words of every cell, Check Document Now, the guesses, the automatic
  corrections and Change Back to (B-325). Numbers, dates and formulas have no
  marks. A typed letter reads only the row that it changes.
- AC-19. The phonetic guide goes over letters selected in a cell, and the row
  grows for it (B-326). A text whose looks are all taken off is a plain text
  again.
- AC-20. Text typed over a cell takes the look of its first letter. After
  Delete the cell has the look it had with no formatted text.
- AC-21. Formatted text pasted over a cell goes whole into it, with its lines and
  its look, and the cell stays in edit. Plain text goes in rows and columns, or
  into the text while the cell is edited.
- AC-23. An address that is all the text of a cell takes the style Link when the
  cursor leaves, unless Apply Link Style is off (D-212).
- AC-24. A file keeps the lists of a cell and the readings over its letters: ODF,
  Word and EPUB, which shows the labels.

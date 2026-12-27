# B-249: the context menu of Desk Tables

A piece of part 8 of [phase C1](../phases/C1.md) that waited for part 9.
Part 8 gave Desk Writer and Desk Slides a context menu for each kind of
selection, as their mockups 66 draw (D-091). Desk Tables kept its own
menu. Its cells were edited by its own canvas until part 9 made its
edits operations of `desk-model` (B-166, B-167).

## Goal

The right click, the Menu key and Shift+F10 on the canvas of Desk Tables
open the menu that mockup `tables/66-menu-context` draws. The function
that builds the menu of cells of the other two apps builds it too (rule
34, D-058).

Today the menu is the same for every selection. It has Undo and Redo,
the four commands that add rows and columns, Show Table Name, Show in
Inspector and Delete Table.

## Acceptance criteria

- AC-1. With cells selected, the menu has the sections of the mockup, in
  its order:
  - Cut, Copy, Paste, Paste Formula Results, Clear;
  - Add Row Above, Add Row Below, Delete Row;
  - Add Column Before, Add Column After, Delete Column;
  - Merge Cells, and the submenu Autofill Cells with the four directions
    and the two that copy the row above and the column before;
  - Sort Ascending, Sort Descending, Show Highlighting Rules…;
  - Add Comment.
- AC-2. One function of `desk-ui` builds the menu of cells of the three
  apps. What an app changes comes from its profile:
  - the item after Paste: Paste and Match Style in Desk Writer and Desk
    Slides, as Pages has it (PS-1044), and Paste Formula Results in Desk
    Tables, as the mockup draws;
  - Show Highlighting Rules…, in Desk Tables;
  - Add Comment, which Desk Slides gets with phase C3 (S158).

  The function does not ask which app runs.
- AC-3. Each item is a command of the register, with its label written
  once (B-168). The commands of rows and columns keep their keys, Alt
  and an arrow. Pages, Numbers and Keynote have the same (NS-0112 to
  NS-0115). Being shared, they reach the tables of Desk Writer and Desk
  Slides too. Their windows already run them, and Delete Row, Delete
  Column, Clear and the sorts as well (PS-1039 to PS-1041, PS-1045).
- AC-4. An item runs where the app has the command. Where it does not
  yet, it shows off. In Desk Tables the four commands that add rows and
  columns run. The others wait for their rows:
  - cut, copy and paste of cells and Paste Formula Results: T079, C4;
  - Clear: T080, C4;
  - Delete Row and Delete Column: T057, C4;
  - Merge Cells: T062, C4;
  - Autofill: T078, C4;
  - the sorts: T095, C4;
  - Show Highlighting Rules: T090, C4;
  - Add Comment: T092, C3.
- AC-5. A table or a chart selected whole opens the menu the sidebar has
  for it: Move Up, Move Down, the previous and the next sheet, and
  Delete. With nothing selected, the menu of the sheet opens: Rename,
  Duplicate, Move and Delete. Both run as they do from the sidebar.
- AC-6. What leaves the menu stays where else it is:
  - Undo and Redo, in their keys and in Search Commands, which names the
    change (D-093);
  - Show Table Name, in the Table tab of the Inspector and in the menu
    of the table bar;
  - Show in Inspector, in that menu and in the button of the header bar.
- AC-7. The Menu key and Shift+F10 open the menu of the selection, as
  the right click does.

## Out of this item

- The commands that AC-4 leaves off. They come with their rows, in
  phases C3 and C4.
- The items of the menu of cells of Numbers 16.0 that the mockup does
  not draw. D-091 drops them in the other apps too, and each keeps its
  row:
  - Freeze Header Rows and Columns: NS-1112, C4;
  - Show Sort Options: NS-1115, T3;
  - the filters: NS-1116, T3;
  - Show Category Options: NS-1117, T3;
  - Unmerge Cells, which Merge Cells does on a merged cell: NS-1118,
    D-088;
  - Copy Snapshot: NS-1121, T3;
  - Wrap Text: NS-1122, C4.

## How it is checked

- AC-1 to AC-3: a test of `desk-ui` reads the menu of cells of each
  profile. The check of the register, `commands::problems`, passes for
  the three apps.
- AC-4 and AC-5: a test of Desk Tables reads which menu each kind of
  selection opens.
- AC-6: a test of `desk-ui` reads the named Undo of Search Commands.
- AC-7: the UI test of Desk Tables opens the menu with the Menu key and
  Shift+F10, as before.
- The screen is captured and compared with mockup `tables/66`.

## Assumptions

- D-094 (assumed): the context menu of Desk Tables follows its mockup
  66, as D-091 has the other two follow theirs. A table or a chart
  selected whole, and the sheet with nothing selected, open the menus
  that the sidebar already has for them.

## Questions for the maker

None.

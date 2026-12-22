# B-168, B-135: the command register

Parts 7 and 8 of [phase C1](../phases/C1.md): the register of commands,
and the commands that turn off where they do not apply. It serves SF-08,
SF-09, SF-10 and SF-33 of
[`corpus/shared-functions.tsv`](../../corpus/shared-functions.tsv).

## Goal

Today a command of Desk is written in up to five places: its action, its
row of a menu, its key, its row of the shortcuts window, and the place
that turns it on and off, which most commands do not have. Desk Tables
writes them all a second time. The register writes each command once. A
user then finds the same command, with the same name and key, in the
menus, in the context menu, in the shortcuts window and in Search
Commands, and finds it off where it cannot act, as in iWork 16.0. The MCP
server of X1 offers the same commands (D-061).

## Acceptance criteria

The register:

- AC-1. A command has one entry: its id, its name, the name iWork 16.0
  gives it when that differs, its keys, its label in the menus, and what
  must be selected for it to apply. The menus hold where it is (D-085).
- AC-2. The shared commands are entered by `desk-ui`, and each app adds
  its own through its profile. Two commands with one id fail a test.
- AC-3. Every action a menu, a button or a key runs is in the register. A
  test walks the main menu, the Insert menu and the context menus of
  each app and fails on an action that is not.

What reads it:

- AC-4. The main menu, the View menu, the Insert menu and the context
  menus are built from the register. Their order and their sections are
  those of screens `60-menu-main`, `61-menu-insert` and `66-menu-context`
  of each app.
- AC-5. Every key of the app is set from the register, and nowhere else.
  Two commands that can be on together cannot share a key: a test fails.
  Where GNOME and iWork give a command different keys, the key of GNOME
  is first (D-017, D-022).
- AC-6. The shortcuts window lists every command that has a key, in the
  sections of screen `85-shortcuts`. It has no list of its own.
- AC-7. Search Commands lists every command of the register with its
  menu and its key, as screen `86-commands` draws. It finds a command by
  its name, in any order of the words and without accents, and by the
  name iWork gives it.
- AC-8. A command that is off shows dimmed in Search Commands, after
  those that are on, and Enter does not run it (D-072).

Commands by selection:

- AC-9. What a command needs is a rule over a summary of the state: the
  kind and the number of the things selected, whether text is selected,
  whether the clipboard has something to paste, and what the document
  has (comments, changes, more than one page, a page template being
  edited).
- AC-10. A command whose rule fails is off in every place that shows it,
  and its key does nothing. The state follows the selection at once, with
  no wait the user can see.
- AC-11. For each row of `corpus/pages-survey.tsv` whose place starts
  with "Menu state", in scope and with a command in Desk, the rule gives
  what the row says, on or off. A test reads the rows. A row Desk
  answers another way by a decision is listed in the test with its
  decision.
- AC-12. A right click, and the Menu key, open the context menu of what
  is selected: text, a cell, an object of each kind, a page thumbnail, a
  slide. The menu holds the commands that belong to that kind, and one
  that is off shows dimmed. No menu is cut at the edge of the window.
- AC-13. With nothing registered for a kind of selection, no context
  menu opens.

## Steps

The register is built in steps, each a pull request.

| Step | What it builds | Criteria |
|---|---|---|
| 1 | The register, the keys and the Keyboard Shortcuts dialog. Its sections are those of D-084. | AC-2, AC-5, AC-6, AC-1 but the menus, the name of iWork and the selection |
| 2 | The menus and Search Commands, by D-085. The context menus by kind wait for step 3. | AC-1 but the selection, AC-3, AC-4 but the context menus, AC-7, AC-8 |
| 3 | Part 8, first step: the state, the rules (D-086), and the commands that turn off with the pointer in the text, a word selected, nothing selected in a page layout document and a page template being edited. | AC-1 the selection, AC-9, AC-10, AC-11 for those four |
| 4 | The objects by kind: shapes, lines, images, masks, galleries, movies, sounds, charts, equations, groups, and several together, by D-087. The commands Desk lacks for them (the chart items, Remove Background, the placeholders) wait for the phase of their function. | AC-11 for those |
| 5 | The tables, their cells, rows and columns, by D-088. The commands of tables Desk lacks wait for B-122. | AC-11 for those |
| 6 | The context menus by kind of selection. | AC-4 the context menus, AC-12, AC-13 |
| 7 | What was left on: Page Break, Reapply Page Template, Previous and Next Page, Zoom to Selection, Equation and the alignment, and the pane of objects of different kinds, by D-104. | AC-11 for those |

## Out of this item

- The commands themselves keep the behaviour they have. A command that
  Pages has and Desk lacks comes with the phase of its function.
- The state of the menus of Numbers and Keynote 16.0 has no rows in the
  surveys yet. Keynote is read on the Mac at the start of C1 (B-157).
- The tools of the MCP server are made from the register in X1 (D-046,
  D-061).
- Customizing the keys is not in scope.

## How it is checked

- AC-1 to AC-3, AC-5: unit tests of `desk-ui`.
- AC-4, AC-6, AC-7: the screens captured and put beside their mockups,
  and UI tests through the accessibility tree.
- AC-8, AC-10, AC-12, AC-13: UI tests through the accessibility tree.
- AC-9, AC-11: the test that reads the 1,488 rows of the state of the
  menus of Pages 16.0.
- The context menus are compared with those of Pages, Numbers and
  Keynote 16.0 on the Mac, by the rows of SF-33.

## Assumptions

- D-072, assumed: Search Commands shows a command that is off, dimmed.
- D-086, assumed: the rules are a closed list over the state, and the
  window turns an action on only when what it wanted and the rule both
  hold.
- D-087, assumed: the commands of objects turn off by the kind, the
  number and the place of the objects selected; the order commands turn
  off where Arrange would move nothing.
- D-088, assumed: Merge Cells needs more than one cell and less than a
  whole row or column, and Autofill needs more than one row or column
  with something to fill.
- D-104, assumed: Add Page is a command apart from Page Break, objects
  of different kinds have the Arrange tab alone, and Reapply Page
  Template is on when the page is no longer as its template has it.
- D-085, assumed: the menus take their labels from the register, a place
  may label a command by the place, and Search Commands shows the path
  of the command in Desk and matches the start of each word.
- The rule of a command is code and not text: a function over the
  summary of AC-9. The MCP server of X1 reads the same summary.

## Questions for the maker

None.

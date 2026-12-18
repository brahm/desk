# B-165: Desk Tables in the shared window

Part 5 of [phase C1](../phases/C1.md). It comes after the profile, the
header bar, the sidebar and the frame of the Inspector, which
[B-165-shared-window.md](B-165-shared-window.md) specifies. A screen is
named here as its row of [`screens.tsv`](../mockups/screens.tsv) names
it.

## Goal

Desk Tables shows the window of the three apps, built from its profile.
Today it has a window of its own in `crates/desk-ui/src/tables`: 3,896
lines with a header bar, an Inspector, a main menu, a zoom menu and a
shortcuts window that repeat the shared ones. After this part the app
keeps only what it alone has: the canvas of the sheet, the formula bar
and the bar of the sheets.

## Acceptance criteria

The code:

- AC-1. Desk Tables starts with `desk_ui::run(profile)`, as the other
  two apps. `crates/desk-ui/src/tables` is gone.
- AC-2. What Desk Tables alone has lives in `crates/desk-tables`, and
  enters the window through its profile: the canvas of the sheet, the
  formula bar, the bar of the sheets, its sidebar pages, its levels and
  its commands. `desk-ui` names none of them.
- AC-3. No header bar, split view, frame of the Inspector, main menu,
  zoom menu or shortcuts window is built outside `desk-ui`. A step of
  `scripts/project-checks.sh` fails when an app builds one.

The window:

- AC-4. The header bar is the shared one, at every width, with the
  breakpoints of 720, 520 and 400 px (`tables/01-window`,
  `tables/90-narrow-640` to `tables/95-narrow-360-insert`). The profile
  of Desk Tables has no Add button.
- AC-5. The document area is that of the profile. From the top: the
  formula bar, the canvas of the sheet with the shared zoom control
  over its corner, and the bar of the sheets with the +, the sheet
  switcher and the instant calculations. View > Formula Bar shows and
  hides the formula bar, as today.
- AC-6. The sidebar has the pages of the profile: the tables and
  charts of the sheet, the table styles, the comments, the search
  results and the formula list (`tables/50-sidebar-objects` to
  `tables/56-sidebar-switcher`). Its header has the content switcher
  alone (D-066).
- AC-7. A sheet is added with the + of the bar of the sheets, whose
  menu has Blank Sheet and Duplicate Sheet. A table is added with its
  button of the header bar or with Insert.
- AC-8. A right click on a table or a chart of the sidebar, and the
  Menu key on it, open its menu of today: Move Up, Move Down, Move to
  the Previous Sheet, Move to the Next Sheet and Delete. The same on a
  sheet of the switcher: Rename, Duplicate, Move Left, Move Right and
  Delete.
- AC-9. The Inspector has the levels Format, Data and Sheet (D-067).
  Format shows the pane of the table of today inside the shared frame,
  under the title Table. Data shows the note it shows today. Sheet shows
  the name of the sheet and the counts of sheets, tables and charts,
  which the Document level shows today.
- AC-10. The main menu, the View menu and Insert are the shared ones
  (`tables/60-menu-main`, `tables/61-menu-insert`). The profile adds
  Previous Sheet and Next Sheet, the Formula Bar entry of View, and to
  Insert the sheet, the rows and columns, and Function.
- AC-11. The shortcuts window is the shared one, with the section
  Sheets and Tables of the profile. Every key that the shortcuts window
  of Desk Tables lists today works, and a UI test presses each one.
- AC-12. The Settings are the shared ones, with the rows of the profile
  (`tables/81-settings-general`). `preferences::show_for` takes no flag
  of the app.
- AC-13. A document of Desk Tables is a tab of the shared frame. It
  moves to another window with its sheet, its selection and its Undo
  history, as today.

What stays as it is:

- AC-14. Every UI test of Desk Tables of today passes. A test changes
  only where this page changes the screen: the + of the sidebar, which
  is gone, and the level named Sheet. The pull request lists each test
  it changed.
- AC-15. Every control of the formula bar and of the bar of the sheets
  has the name and the role a screen reader finds today, and is reached
  with Tab. The canvas keeps its role and its name.
- AC-16. Below 720 px the formula bar and the bar of the sheets stay.
  At 360 px nothing of them is clipped, in English and in Brazilian
  Portuguese (`tables/94-narrow-360`).

## Out of this item

`tables/01-window` draws more than this part builds. Each difference is
a change of [`changes.tsv`](../mockups/changes.tsv) with its phase:

| What the mockup draws | Change | Phase |
| --- | --- | --- |
| The chooser when the app opens | `tables-chooser` | C1, part 10 |
| The six object buttons working, and the panes of chart, shape, image and text | `object-buttons`, `tables-objects` | C2 |
| The formula menu of the header bar, and the formula editor in the cell | `tables-formula`, `tables-formula-bar` | C4 |
| The cell cursor in the accent color, the pane of the sheet, and the count of the instant calculations | `tables-cursor`, `tables-sheet`, `tables-sheet-bar` | T1 |
| Add Category and Pivot Table in the header bar, and the tabs of Data working | `tables-category`, `tables-data` | T3 |

The menus built from the command register, and the commands that go
off by selection, are parts 7 and 8
([B-168-command-register.md](B-168-command-register.md)). The document
of sheets in `desk-model` and the edits as operations are part 9
([B-166-containers-and-surfaces.md](B-166-containers-and-surfaces.md)).

## How it is checked

- AC-1 to AC-3: the build, and the new step of the checks.
- AC-4 to AC-13: UI tests through the accessibility tree, and each
  screen captured and put beside its mockup by the procedure of the plan
  of C1. A difference that is not in the table above is corrected, or
  becomes a row of the backlog with its phase.
- AC-14 to AC-16: the UI tests of `ci/ui-test.sh` of today, and the
  count of controls a screen reader finds in each bar before and after.
- The window is checked against Numbers 16.0 on the Mac, by the rows of
  the survey of SF-03 and SF-05.

## Assumptions

- The Sheet level shows what the Document level shows today until T1
  builds its pane (AC-9). The mockup draws the pane of T1.
- The code that Desk Tables alone has moves to its own crate (AC-2), as
  [shared-components.md](../shared-components.md) says of an extension.

## Questions for the maker

None.

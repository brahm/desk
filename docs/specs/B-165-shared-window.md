# B-165, B-173, B-180: the shared window

The first four parts of [phase C1](../phases/C1.md): the profile, the
header bar, the sidebar and the frame of the Inspector. The approved
mockups of [docs/mockups](../mockups/README.md) are the visual reference
(D-064). A screen is named here as its row of
[`screens.tsv`](../mockups/screens.tsv) names it.

## Goal

The maker asked on 17 December to build the interface from the mockups,
the shared components first and then each app on them. A user of Desk
Writer, Desk Tables or Desk Slides finds one window: the same header bar,
sidebar and Inspector, with what the app adds. The code of the window is
one, in `desk-ui`, and each app gives it a profile (D-058).

## Acceptance criteria

The profile:

- AC-1. Each app starts with `desk_ui::run(profile)`. `run_tables` and
  the `Opener` argument of `run` are gone.
- AC-2. No code of `desk-ui` outside its tests names an app or asks
  which one is running. A step of `scripts/project-checks.sh` fails when
  one does.
- AC-3. With the profile of Desk Writer the window is the one of today:
  the UI tests of Desk Writer pass with no change to them.
- AC-4. A profile with no Add button, no tools, one sidebar page or one
  level gives a window with no gap where they would be, and no switcher
  for the one page or level.

The header bar:

- AC-5. At 1280 px it holds, from the start: Sidebar, the Add button of
  the profile, Insert, and Table, Chart, Text, Shape, Media and Comment.
  Then the title with the folder under it. Then the tools of the
  profile, Open Documents, Find, Inspector and the main menu. Screen
  `01-window` of each app.
- AC-6. Add Slide of Desk Slides sits before Insert and opens the slide
  layouts (`slides/67-popover-add-slide`). The header of the sidebar has
  the content switcher alone, in the three apps.
- AC-7. Below 720 px the sidebar is an overlay, the six object buttons
  are the first section of Insert, and Open Documents leaves the header
  bar (`90-narrow-640`, `91-narrow-640-sidebar`).
- AC-8. Below 520 px the Inspector is an overlay too (`92-narrow-500`,
  `93-narrow-500-inspector`).
- AC-9. Below 495 px Find leaves the header bar and stays in the main
  menu and on Ctrl+F, and the Add button of the profile is the first row
  of Insert. At 360 px no button is clipped, in English and in Brazilian
  Portuguese (`94-narrow-360`, `95-narrow-360-insert`). Nor is one at any
  width when the window has Minimize and Maximize beside Close, and its least
  width is then 416 px (D-267).
- AC-10. The Sidebar and the Inspector buttons are pressed exactly while
  their pane shows, at every width.
- AC-11. The zoom menu is one for the three apps, with the entries of
  the surface: Fit Width and Fit Page for a page, Fit Slide for a slide.
  It opens with the look of a menu, not black (B-176).
- AC-12. Every button has a name for the screen reader and a tooltip,
  and is reached with Tab. F9 shows and hides the sidebar and F10 opens
  the main menu, as today.

The sidebar:

- AC-13. The content switcher lists the pages of the profile in its
  order, and a new window shows the first.
- AC-14. A right click on a thumbnail of a page or of a slide, and the
  Menu key on it, open its menu. The app does not end (B-132, B-174). The
  test fails before the fix.

The frame of the Inspector:

- AC-15. The first level shows the levels of the profile: Format and
  Document; Format, Data and Sheet; Format, Animate and Document.
- AC-16. Under Format, a title names the selection and the tabs are
  those of [the interface page](../interface/README.md#the-inspector).
  With one tab the tab switcher goes away.
- AC-17. The pane is 332, 372 or 404 px wide, as its mockup (D-065), and
  332 px below 720 px.
- AC-18. A pane of today shows inside the frame with every control it
  has today. The count of controls a screen reader finds in each tab is
  the same before and after.
- AC-19. A level with no pane built yet shows the status page it shows
  today, as the Animate level of Desk Slides does.

## Out of this item

- Desk Tables in the shared window is part 5 of the plan, and the
  Settings, Help and the shortcuts window part 6. Each gets its page
  when it starts.
- The rows of Libadwaita inside each pane come with C2 to C5 (B-180,
  B-182).
- The dark style, high contrast and the submenus of the main menu have
  no mockup yet (B-181).

## How it is checked

- AC-1 to AC-4: unit tests of `desk-ui`, the new step of the checks, and
  the UI tests of `ci/ui-test.sh`.
- AC-5 to AC-11 and AC-15 to AC-17: each built screen captured and put
  beside its mockup, by the procedure of the plan of C1, and a UI test
  through the accessibility tree at each width.
- AC-12, AC-13, AC-18 and AC-19: UI tests through the accessibility
  tree.
- AC-14: a UI test that fails first.
- The header bar and the menus are checked against Pages, Numbers and
  Keynote 16.0 on the Mac, by the rows of the surveys of SF-03 and SF-05.

## Assumptions

- D-070 and D-267, assumed: the breakpoint of 495 px.
- A level with nothing built keeps the status page of today (AC-19). The
  mockups draw the level with its future panes, and those come with the
  phase that owns them.

## Questions for the maker

None.

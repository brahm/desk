# The mockups of the plan

*The approved picture of every screen of Desk Writer, Desk Tables and Desk
Slides. The maker approved them on 17 December 2026 (D-064), and the dark
style, high contrast and the submenus of the main menu on 22 December
(D-106), with the panes of every kind of object (D-112), and the text and
its styles (D-157), the bar of the pen and the comment on a sheet or a
slide itself (D-170) on 24 December, and the badge of an object with a link
(D-204) and the tables (D-205) on 25 December, and the formulas (D-281)
and the charts (D-282) on 27 December. They are the visual reference of
what phases C1 to C6 and the phases of each app build.*

The plan of 17 December builds once every function that two or three apps
share (D-058). These mockups draw the window that way: one shell, and a
profile for each app (D-059). The header bar, the sidebar, the Inspector,
the menus, the chooser, the settings and the dialogs are the same code in
the three apps. What an app adds comes from its profile.

## What is here

| File | What it is |
| --- | --- |
| [`writer/`](writer), [`tables/`](tables), [`slides/`](slides) | One picture for each screen of each app: the window, each tab of the Inspector, each page of the sidebar, the menus, the popovers, the chooser, the settings, the dialogs and the narrow window. |
| [`panes/`](panes) | Each tab of the Inspector whole, cut to the pane. A screen of 720 px shows only the top of a long pane. |
| [`pt-BR/`](pt-BR) | The pictures that the Portuguese pages of the site show, with the text in Portuguese. |
| [`screens.tsv`](screens.tsv) | One row for each screen: its picture, its whole pane when it has one, and the changes it shows. |
| [`changes.tsv`](changes.tsv) | What changes from the apps of today, why, the rows of the backlog, of the shared functions and the decisions it serves, and the phase it enters. |

The pictures are real windows, drawn with GTK 4.24 and Libadwaita 1.10 by
[`docs/interface/mockups/plan.py`](../interface/mockups/plan.py). The
panes of the Inspector come from
[`panes.py`](../interface/mockups/panes.py), which lists every control the
three apps had on 17 December, read through the accessibility tree. So a
pane of a mockup leaves out nothing the app has.
[`docs/interface/README.md`](../interface/README.md#drawing-the-mockups-again)
says how to draw them again.

The comparison of each screen with iWork 16.0 and with the apps of 17
December is not in the repository, because it holds captures of Apple
software (D-011). It is in the project files of the maker, in
`mockups-plano`.

## How they are used

1. Before a screen is built, read its row of `screens.tsv` and the
   changes it names. The rows of the backlog they cite say what to build.
2. After it is built, capture the real window at the same size and
   compare it with the picture here.
3. A difference is fixed. One that is left becomes a row of the backlog
   with its phase (D-064), never a loose note.

A mockup changes only with the maker. The new picture is drawn by
`plan.py`, approved, and stored with `store.py`, in the same change as the
decision that records it.

## What the maker chose

| Choice | Decision |
| --- | --- |
| The panes of the Inspector use the groups and the rows of Libadwaita. | D-065 |
| Add Slide sits in the header bar, and the sidebar has no + in any app. | D-066 |
| The second level of the Inspector of Desk Tables is named Data. | D-067 |
| The Document level of Desk Slides has Document and Audio alone. | D-068 |
| The chooser is one page now, and gains the list of categories with the templates. | D-069 |
| Under 400 px, Find and Add leave the header bar. | D-070 |
| Desk Slides says slide layouts, not master slides. | D-071 |
| What stands under a list, such as the samples of the styles, has a space of 12 pixels above it, in every screen. | D-112 |

## Where GNOME and iWork differ

| Point | GNOME | iWork 16.0 | What holds in Desk | Decision |
| --- | --- | --- | --- | --- |
| Menu bar | None: a main menu at the end of the header bar | 11 menus with 205 to 225 commands in each app | GNOME. The commands go to the main menu, Insert, the context menus and Search Commands | D-008, D-022 |
| Toolbar | A header bar with few buttons, not customizable | A customizable toolbar | GNOME, with the six object buttons showing, so that nothing the toolbar of iWork shows is hidden. Customize Toolbar stays out | D-008 |
| Save | It varies from app to app | Automatic saving with versions | iWork: the document saves itself and the menu has no Save | D-001, D-025 |
| Document tabs | `AdwTabBar`, Ctrl+PageUp and Ctrl+PageDown, Ctrl+T | The tabs of the window of macOS | GNOME. The sheets of Desk Tables move to Alt+PageUp and Alt+PageDown | D-023, D-024 |
| Shortcuts | Those of GNOME | Those of iWork with Command | GNOME first, then that of iWork with Ctrl | D-017, D-022 |
| Format pane | A utility pane with rows of Libadwaita | A pane with compact controls of AppKit | GNOME: the native widgets of Libadwaita | D-007, D-065 |
| Add Page and Add Slide | No rule | A button in the toolbar | iWork: in the header bar, before Insert | D-043, D-066 |
| The + of a new style | No rule | At the top of the style menu | iWork: + and Update at the top of the menu. The Styles page of the sidebar keeps its + at the foot | D-043 |
| Settings | `AdwPreferencesDialog` with pages | A window with three tabs | The two agree: three pages | D-007 |
| Export | The file dialog of GNOME | One sheet with a tab for each format | iWork for the options, GNOME to choose the file. Only the formats in scope | D-019, D-053 |
| Print | The print dialog of GNOME | The print pane of the app | GNOME, with a tab of the app | D-022 |
| Help | Yelp, F1 | A Help menu | GNOME | D-016 |
| Features of Apple platforms | The equivalent of GNOME when there is one | iCloud, Continuity, the remote, Use My Card | The equivalent of GNOME, or it does not apply | D-005 |
| Formula bar | No rule | Numbers 16.0 has none; Numbers '09 had one | Kept in Desk Tables, from Numbers '09 | SF-53 |
| List of tables in the sidebar | A navigation sidebar | Numbers 16.0 has none; Numbers '09 had one | Kept in Desk Tables | D-008 |
| Narrow window | The window adapts to its width | A wide window, with no narrow form | GNOME: breakpoints at 720, 520 and 400 px, down to 360 px | D-022, D-070 |
| Master slides | No rule | Keynote 16.0 says slide layouts; Keynote '09 said master slides | iWork 16.0: slide layouts | D-045, D-071 |
| Name of the Data level | No rule | Organize | Data | D-067 |
| Info tab in Desk Slides | No rule | Keynote has none | None | D-068 |
| Template chooser | No rule | A list of categories on the left | One page now; the list comes with the templates | D-069 |

## What they leave out

- The panes of the objects, of the text, of the tables and of the charts
  show every control they will have (D-112, D-157, D-205, D-282). The row
  Hidden Data of a chart enters in phase T2 (T118), and the chart that
  keeps its link to a spreadsheet in phase X1 (B-014).
- The Data and Sheet levels of Desk Tables and the Animate and Document
  levels of Desk Slides were drawn from Numbers and Keynote 16.0. Today
  they do not exist, are empty, or show the pane of Desk Writer.

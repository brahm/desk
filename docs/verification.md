# Verification

What Desk checks its work against, where, and how it records the
result. "It looks right" is not a check.

## The references

| Reference | Used for | Where it runs |
| --- | --- | --- |
| Pages, Numbers and Keynote 16.0 (the current iWork, D-045; 15.4 until 2026-12-15) | Behaviour, layout, interface tests and the parity documents of every feature the two versions share (D-001, D-020) | The owner's Mac (`AMACL253W9RM6`), by controlling its screen |
| iWork '09 (9.3) | The features only iWork '09 has, kept by D-002 and D-003, and their parity documents | The Lion virtual machine with screen capture, built for this |
| OpenDocument 1.3 | What Desk writes, against the schemas; every `desk:` extension is defined in [odf-extensions.md](odf-extensions.md) | CI (`ci/validate-odf.sh`, `ci/check-extensions.py`) |
| The GNOME HIG and Libadwaita | The window and its components, where GNOME and iWork differ (D-022) | By reading, and the UI tests through the accessibility tree (`ci/ui-test.sh`) |
| The approved mockups, [docs/mockups](mockups/README.md) (D-064) | How each screen and each pane of the three apps looks: a built screen is captured at the size of its mockup and compared with it, and a difference is fixed or becomes a row of the backlog | Under Xvfb with the libraries of GNOME 51 (`desk-gnome-51`) |

When two references disagree, the decisions say which one wins: GNOME over
iWork for the interface and shortcuts (D-022), 16.0 over '09 where both
have the feature (D-001).

The project extracts nothing from Apple software, and no template, font,
image or format definition of Apple enters the repository (D-011). The
reference cases are documents the project makes on these machines.

## Reference cases

A reference case is an input made with, or taken from, the reference, plus
the output the reference gives. Name each case after the inventory row it
checks, so that a failing test points to the row. Keep cases made by the
project; never commit material whose licence forbids it.

## Parity documents

Some items have no test and need a look at the reference: screenshots, or
documents side by side. That comparison is a document of its own. It says
what the check compared, on which version and machine, on which day, what
matched, what did not, and the row it belongs to. It stays with the
reference cases, or the inventory row links to it.
[`corpus/mac-review.tsv`](../corpus/mac-review.tsv) lists the reviews made
on the Mac, and [`corpus/vm-review.tsv`](../corpus/vm-review.tsv) those
made on the Lion virtual machine. The cases and their matrices are in
[corpus](../corpus/README.md).

The survey of Pages 16.0 against Desk Writer is
[`corpus/pages-survey.tsv`](../corpus/pages-survey.tsv). It has one row
for each menu item, control, setting, shortcut and handle of Pages. Each
row says what Desk has for it and how that was checked. It also names
the row of the backlog that owns what is left.

The survey of Numbers 16.0 against Desk Tables is
[`corpus/numbers-survey.tsv`](../corpus/numbers-survey.tsv), made the
same way. It also has one row for each function and for each topic of
the guide of Numbers. Each row names the row of the matrix that has the
feature, or the `NXVI` row that the survey added for it, and the phase
of the roadmap that owns it.

The survey of Keynote 16.0 against Desk Slides is
[`corpus/keynote-survey.tsv`](../corpus/keynote-survey.tsv), made the
same way. It also has one row for each transition, build and action,
for each key of the slideshow and for each topic of the guide of
Keynote. Its `KXVI` rows are what it added to the matrix of Desk Slides.
What only Keynote '09 has comes from the inventory of 14 November on
the Lion virtual machine, and the rows that the inventory did not see on
the screen name the row of the backlog that reads them there.

[`corpus/shared-functions.tsv`](../corpus/shared-functions.tsv) crosses
the three surveys by function, and
[`corpus/code-validation.tsv`](../corpus/code-validation.tsv) marks each
item that has code as reusable, to adjust, to review or to refactor.
`corpus/inventory/shared.py` writes the counts of the first and the whole
of the second ([shared-components.md](shared-components.md)).

## What the surveys left unread

Some rows could not be read when the surveys were made. Each one has a
row of the backlog, and this table says where and how it is read. The
phase is the one that needs the answer; the reading is made when that
phase starts.

<!-- prose: ok: a table of readings, one definition per cell -->
| Row | What is unread | Where and how | Phase |
| --- | --- | --- | --- |
| B-134 | The rest of Pages 16.0: the popovers and the toolbar, Reapply Page Template, an object that snaps to a guide, the guides of a page template, the pane of a web video, and the keys with no menu item | The Mac, by controlling its screen, in one session. The items shown only with Option held follow D-062, and the names of the pictograms D-063 | C1 |
| B-157 | Keynote 16.0: the state of the menus by selection; a slide layout made, duplicated, renamed, deleted and dragged; images dragged to the navigator; the topics of the guide that did not download | The Mac, in the same session as B-134. The guide is read on help.apple.com | C1 |
| B-158 | Keynote 16.0: the lists of stroke styles and line ends, the Adjust Image and Colors windows, the context menus of a line, an equation, a sound, a drawing and the headers of a table, hyphenation, Record Slideshow and live video | The Mac. The maker allows the microphone and the camera for the two recordings. The pointer over a handle follows D-062 | C2 |
| B-116 | Whether Pages refuses to delete a style of its Blank template | The Mac | C3 |
| B-161 | Keynote 16.0: the formula editor and the Functions browser on a slide, the chart data editor, the controls of a pie, a 3D and an interactive chart, a table pasted from Pages or Numbers | The Mac | C4 |
| B-159 | Keynote 16.0: the directions of each transition and build, the build ins that share a name with a build out, the builds of a chart, an effect set on a slide layout, and 28 names of effects in English | The Mac, with the language of the system set to English for the names | S3 |
| B-160 | Keynote 16.0: Customize Presenter Display, and two links of the Add Link popover. The slideshow on two displays and the remote control need hardware | The Mac for the first two. The guide of Keynote for the others, by D-062, until the maker connects a second display | S4 |
| B-162 | Keynote '09: the Import Styles sheet | The Lion virtual machine | S1 |
| B-163 | Keynote '09: a Smart Build with its editor, and the notice of an effect the graphics card cannot play. Magic Move and the direction lists do not play there, for lack of video memory | The Lion virtual machine. What it cannot play is read in the guide of Keynote '09, by D-062 | S3 |
| B-133 | 209 rows of the survey of Pages 16.0 whose behaviour was not run in Desk Writer | Desk Writer running, row by row, in the phase of each function: 87 in C1, 35 in C2, 30 in C3, 16 in C4, 14 in C5 and 27 in W7, which closes the row | W7 |
| B-172 | 37 items of Desk Writer with code that no row of the survey cites | A test that cites the item, or Pages 16.0 on the Mac when the item has a control there | W7 |
| B-142, B-156 | 22 rows of the window that Numbers and Keynote 16.0 mark the same by presence alone | Desk Tables and Desk Slides running, once they share the window | C1 |
| B-145 | 9 settings of Desk Tables that wait for text boxes and objects | Desk Tables running | C2 |
| B-002, B-144 | The text and object features of Desk Slides, and 4 rows of Desk Tables that wait for comments and spelling | The two apps running | C3 |
| B-143 | 115 rows of Numbers 16.0 marked the same by presence alone, most of them functions | Desk Tables running, each function against the result Numbers gives on the Mac | C4 |

The MCP servers of Pages, Numbers and Keynote 16.0 are not read. They
need a subscription the Mac of the maker does not have, and the guides
name no tool. D-061 takes the tools of Desk from its own command
register, and closed B-148 and B-164.

## Recording the result

The inventory row says how the check of the item went (`note`) and its
status. An item is done only after a check against its reference, when
nothing asks for a second look (`review` is `-`).

# Shared components

What Desk Writer, Desk Tables and Desk Slides have in common, and where
each common function is built. Pages, Numbers and Keynote 16.0 share most
of what they do, and Desk builds each shared function once (D-058). This
page says how. [architecture.md](architecture.md) has the crates and the
document model that the components stand on.

## The rule

1. A function that two or three apps have is built once, in a shared
   component.
2. What changes from app to app is configuration, or an extension that
   the app registers. It is never a copy of the code.
3. No shared code asks which app is running. It reads the profile of
   the app.
4. A shared component comes before the phases that use it in
   [roadmap.md](roadmap.md).

[`corpus/shared-functions.tsv`](../corpus/shared-functions.tsv) is the
register behind the rule. It has one row for each function: the apps that
have it, whether it is the same in them, how it varies, the component
that does it and the phase that owns it. Every row in scope of the
[inventory](inventory/README.md) is named by a function there before it
is built. `corpus/inventory/shared.py --check` fails otherwise, and
`scripts/project-checks.sh` runs it.

## What the surveys show

The three surveys of the corpus have 6,431 rows: 3,263 of Pages, 1,769 of
Numbers and 1,399 of Keynote. `corpus/inventory/shared.py` gives each
row its function. The result, on 2026-12-17:

| Functions | Count | What it means for Desk |
| --- | --- | --- |
| In the three apps, the same in all | 36 | Built once, with nothing for an app to add |
| In the three apps, with options of an app | 23 | Built once; each option is an entry of a profile or an extension |
| In one app alone | 10 | Built in the phases of that app |

So 59 of the 69 functions are shared. The ten others are the structure
of a text document, mail merge and change tracking in Desk Writer; the
sheets and the Organize tools in Desk Tables; the slides, the animation
and the slideshow in Desk Slides; the guide of Keynote; and what only
Numbers '09 and Keynote '09 have.

## The components

<!-- prose: ok: a table of components, one definition per cell -->
| Component | What it does for the three apps | Where it lives | What an app adds | Phase |
| --- | --- | --- | --- | --- |
| Shell | The window, the document tabs, the header bar, the View menu, the navigation sidebar, the Inspector, the Settings, Help and the general keys | `desk-ui`: the window, `tabs`, `nav_sidebar`, `inspector`, `preferences` | Its buttons, its views, the pages of its sidebar, the levels of its Inspector, its settings | C1 |
| Documents | New, open, recent, save, versions, rename, Move To, the template chooser, Export To, print, password, Reduce File Size, language and region | `desk-ui` over `desk-filters` | Its file formats, its templates, its export formats, its print layout | C1 |
| Commands | The register of commands: each one written once, with its name, its key and what must be selected. It feeds the menus, the context menus, the keys, Search Commands and the MCP server | `desk-ui` over the operations of `desk-model` | Its own commands | C1, and X1 for MCP |
| Canvas | The surface that shows a page, a sheet or a slide. Selecting, moving, resizing and arranging objects. Shapes, lines, images, media, equations and groups. Guides, rulers and the accessibility tree | `desk-ui`: the document area and the object panes, over `desk-layout` and `desk-render` | The kind of its surface; inline objects and text wrap in Writer; the object list and the builds in Slides | C2 |
| Text | The text editor wherever text is: a body, a text box, a shape, a cell, a note. Fonts, styles, lists, substitutions, spelling, Find and Replace, links and comments | `desk-text`, and the editor and the text panes of `desk-ui` | The paged body and its sections in Writer; the outline and Shrink Text to Fit in Slides | C3 |
| Table | The table object: rows, columns and cells, their commands, bars and handles, data formats, conditional highlighting, the formula editor and the functions | `desk-table`, `desk-formula`, the table pane of `desk-ui` | Sort, filters, categories and pivot tables in Tables | C4 |
| Chart | The 26 kinds of chart, their panes, their styles and their data | `desk-chart`, the chart pane of `desk-ui` | Data read from the tables of a sheet in Tables; the builds of a chart in Slides | C5 |
| Files | What a file holds in any app: objects, text, tables and charts, read and written for ODF, iWork and Microsoft Office | `desk-filters`, over `desk-odf`, `desk-iwork` and `desk-ooxml` | The container of its files: text document, spreadsheet or presentation | C6 |

## How an app differs: its profile

An app is a profile and a short `main`. The profile is static data and
functions, as the `Opener` that each app gives `desk-ui`. It
names:

- the container of its documents: pages, sheets or slides;
- its file formats, and the functions that read and write them;
- the buttons of its header bar and the views of its View menu;
- the pages of its sidebar and the levels of its Inspector;
- the pages and the rows of its Settings;
- the commands it adds to the register;
- its templates and their categories.

A component reads the profile and asks nothing else. The Inspector, for
example, shows the levels the profile lists: Format and Document in
Writer; Format, Data and Sheet in Tables (D-067); Format, Animate and
Document in Slides. The code of the Inspector is one.

An extension is code that only one app has and that plugs into a shared
component. The sort rules of Tables extend the table component. The
builds of Slides extend the canvas. The paged body with its sections
extends the text component. The extension lives with its app's own
modules, and the component offers the place where it registers.

The plan of phase C1 (`docs/phases/C1.md`, written when the phase starts)
sets the names and the types of the profile. This page sets what it must
hold.

## Surfaces and containers

A document of `desk-model` holds one container. The target has three:
pages, sheets and slides. Only pages exist today.

A surface is where objects sit: a page, a sheet or a slide. The canvas
draws a surface, and the editors change the objects on it. The same code
then places a shape, edits its text or resizes a chart in the three apps.
What differs is told by the surface:

| Surface | Size | What it holds besides objects |
| --- | --- | --- |
| Page | The paper of the document | The body text that flows from page to page, in a word-processing document |
| Sheet | Grows with its content | Nothing: tables, charts and text boxes are its objects |
| Slide | The size of the presentation | Its layout, its notes, its transition and its builds |

Every edit, in any container, is an operation of `desk-model` with an
inverse (rule 26 of [AGENTS.md](../AGENTS.md)). Undo, automatic saving,
versions and the MCP server all rest on that.

## Where the code stands

Read on 2026-12-17 at commit `b4aaeba`. The apps share crates, and they
do not yet share the window.

- Desk Writer is the default path of `desk-ui`.
- Desk Slides runs the window of Desk Writer. Ten places of `lib.rs`,
  `window.rs`, `window/header.rs` and `preferences.rs` ask which app is
  running. A presentation is a page layout document read as slides.
- Desk Tables has a window of its own in `crates/desk-ui/src/tables`:
  3,896 lines with their own header bar, Inspector, canvas and shortcuts
  window. Its canvas draws the outline of the tables alone. Its undo
  keeps whole copies of the workbook, outside `desk-model`.
- The text editor is made from the paged view, so it does not work in a
  cell of a sheet.
- The filters convert the objects and the tables of Microsoft Office
  inside the modules of the documents of Word (`docx.rs` and
  `docx_read.rs`). Those of ODF and of iWork have modules of their own.
- Already shared and right: the frame of tabs, the navigation sidebar,
  Search Commands, and the object panes, which keep nothing of the page.

[`corpus/code-validation.tsv`](../corpus/code-validation.tsv) marks each
of the 336 items that have code, with the reason and the row of the
backlog that carries the work:

| Mark | Writer | Tables | Slides | Meaning |
| --- | --- | --- | --- | --- |
| Reusable | 10 | 2 | 6 | Right, and the three apps can use it as it is |
| Adjust | 58 | 75 | 48 | Rows of the survey differ or are absent |
| Review | 40 | 8 | 10 | Not run on screen, or cited by no row of the survey |
| Refactor | 49 | 14 | 16 | It has to change to become the shared component |

An item of Tables or Slides that is `Started` has an engine and no use in
its app. It takes the mark of its function, which the survey of Pages
measured in Desk Writer.

The work the marks ask for is in the backlog: B-165 (one window from the
profiles), B-166 (the containers and the surface), B-167 (the edits of
Tables as operations), B-168 (the command register), B-169 (text and
comments on any surface), B-170 (objects on sheets and slides), B-171
(the shared conversions of the filters) and B-172 (the items no row of
the survey cites), beside the rows that the surveys opened.

## The order of the phases

1. C1 builds the shell, the documents, the commands and the three
   containers. After it the three apps open, edit, undo and save in one
   window, so every later component is checked in the three.
2. C2 puts the objects on the three surfaces.
3. C3 makes text and comments work wherever text is.
4. C4 finishes the table object, which is most of Desk Tables.
5. C5 finishes the charts, which read the tables of C4.
6. C6 shares what the file filters convert, once C2 to C5 settled what
   the files must hold.

W7, the four phases of Desk Tables and the five of Desk Slides then
build what one app alone has. A component
phase closes when its functions pass in the three apps, each checked
against its own iWork app as [verification.md](verification.md) says.

## Adding a function

1. Find its row in `corpus/shared-functions.tsv`, or add one.
2. Name the component, the apps and the variation.
3. Add the inventory rows to its `inventory` column.
4. Build it in the component, with the variation in the profiles.
5. Run `corpus/inventory/shared.py --write`, then `--check`.

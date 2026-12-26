# Roadmap

The implementation plan for the target of [goals.md](goals.md), written on
2026-11-16 and replanned on 2026-12-17 around the components the three
apps share (D-058, D-060). The `phase` column of
[`docs/inventory`](inventory/README.md) gives every feature its phase.
[shared-components.md](shared-components.md) says what each component is
and what an app adds to it.

## How a phase runs

1. At the start, list the rows of the inventory in the phase, and for
   each one the rows of the parity matrix that test it. Write the missing
   matrix rows. Specify the ODF extensions the phase needs in
   [odf-extensions.md](odf-extensions.md). A component phase (C1 to C6)
   also lists its functions of
   [`corpus/shared-functions.tsv`](../corpus/shared-functions.tsv), and
   reads on the Mac what the surveys left unread for them
   ([verification.md](verification.md#what-the-surveys-left-unread)).
2. During the work, each feature comes with tests, comments by the
   standard of [CONTRIBUTING.md](../CONTRIBUTING.md), and its row of the
   inventory updated. Check behaviour against iWork 16.0 on the Mac. For
   the features only iWork '09 has, check it against iWork 9.3 on the
   Lion virtual machine (D-020).
3. Give anything left undone a row in
   [`backlog/deferred.tsv`](backlog/README.md) in the same pull request,
   and tell the maker.
4. At the end, work the backlog of the phase, until
   `scripts/check-backlog.py --phase NAME` and `scripts/check-all.sh` pass.
   A row that still cannot be done moves to a named phase, and the maker
   is told. A component phase closes when its functions pass in the three
   apps, each checked against its own iWork app.

## Where Desk is

Read on 2026-12-17 at commit `b4aaeba`: of 503 features in scope, 156 are
done. Desk Writer has six phases closed. Desk Tables and Desk Slides have
a window, and engines that the apps do not use yet. The surveys of Pages,
Numbers and Keynote 16.0 compared the three apps row by row: 1,418 rows
differ or are absent, 389 wait for a run on screen, and 2,513 wait for a
phase to come.

[`corpus/code-validation.tsv`](../corpus/code-validation.tsv) marks the
336 items that have code. 18 are right and reusable as they are, 181 need
an adjustment, 58 need a review and 79 have to be refactored into a
shared component.

## Phases

```mermaid
flowchart LR
    R[R · Replanning] --> B1[B1 · Common base]
    B1 --> W1 --> W2 --> W3 --> W4 --> W5 --> W6
    W2 -. paused for .-> RV[RV · Code review] -. back to .-> W2
    W6 --> K1[K1 · Project kit] --> SA[SA · Security audit]
    SA --> C1[C1 · Shell, documents, commands]
    C1 --> C2[C2 · Canvas and objects]
    C2 --> C3[C3 · Text and comments]
    C3 --> C4[C4 · Table object]
    C4 --> C5[C5 · Charts]
    C5 --> C6[C6 · Files in common]
    C6 --> W7
    C6 --> T1 --> T2 --> T3 --> T5
    C6 --> S1 --> S2 --> S3 --> S4 --> S5
    W7 & T5 & S5 --> X1[X1 · Across the apps and 1.0]
```

The component phases run one after the other, each on the one before.
After C6 the three app tracks can run side by side. The estimate counts
them in sequence.

The security audit runs first. What it finds to delete, merge or split
feeds C1, which rewrites the window.

Phase T4 left the roadmap on 2026-12-17. Every row it had (charts, text
and objects in Desk Tables) is a shared function and moved to C2, C3 and
C5 (D-060).

On 24 November the owner paused W2 after pull request 200 for RV, a
review of all the code written so far (D-027). RV ran in six batches
ordered by risk and ended the same day, with pull requests 202 to 207.
Its reports are in [`review-rv/`](review-rv/README.md).

<!-- prose: ok: the table of phases, one definition per cell -->
| Phase | What it delivers | Inventory rows | Estimate (days) |
| --- | --- | --- | --- |
| **R** Replanning | Goals, decisions, backlog register, inventory, window proposals, ODF catalogue, architecture, this roadmap, contributor guides | - | In progress |
| **B1** Common base | The M+ window in the three apps (the format bar and the bottom bar give way to the Format pane and overlays; documents in tabs; sheet switcher); automatic saving and versions in place of the recovery draft; the reference cases redone on iWork 15.4, except those of features only iWork '09 has, which stay on the Lion virtual machine (D-020); the 20 rows left from the old Writer phase 7 (B-001); full definitions of the 43 existing extensions (B-008); the secondary scenes of the mockups (B-003); matrices and `docs/interface` rewritten for the new target (B-006) and translated to English (B-009); README, site and metainfo (B-007) | 41 | 7 |
| **W1** Writer: to the behaviour of 15 | Text, styles, paragraphs, view and table features that exist as in '09 and now follow 15.4, keeping what the '09 did (D-003) | 11 | 4 |
| **W2** Writer: review | Comment threads with replies, tracking of changes including format and table cells, markup views, the review pane | 9 | 3 |
| **W3** Writer: structure and templates | Page templates, placeholders, live table of contents, bookmarks, mail merge with preview, text and page layout documents | 9 | 3 |
| **W4** Writer: objects and charts of 15 | Shape library, combining and drawing shapes, image gallery, captions, 3D objects, audio recording, new chart types, interactive charts | 20 | 4 |
| **W5** Writer: files | Open `.docx`, current `.pages` (D-011) and LibreOffice ODT in full; export `.docx`, PDF and EPUB from the window; print; password | 19 | 6 |
| **W6** Writer: finish | Help, right-to-left and vertical text, accessibility pass, translations | 3 | 5 |
| **RV** Code review | The code of every crate read for bugs and optimizations in six batches (D-027): panics on malformed files, data lost on the way in and out, wrong results, undo, performance, leaks in the interface, duplicated code; each fix with a regression test; the risk lints of the format libraries on in the CI (D-028) | - | 8 |
| **K1** Project kit | The agent project kit adopted (D-035): its rules in one `AGENTS.md`, its skills, hooks, checks and records; the inventory in its columns under `docs/inventory/`; its dashboard at `/painel/` and in the owner's Artifact | - | 1 |
| **SA** Security audit | The audits the kit runs when it is adopted (D-037): `ponytail-audit` and a standard `security-audit`, starting with the code written after RV (W3 to W6) and the file readers, each finding fixed with a test or kept in `docs/security/`. What it finds to delete, merge or split goes to C1. It took 2 days | - | 2 |
| **C1** Shared: shell, documents and commands | One window for the three apps, made from the profile of each (B-165). The containers of sheets and slides in the model, and one surface for the canvas (B-166). The edits of Desk Tables as operations with an inverse (B-167). The command register, which feeds the menus, the context menus, the keys and Search Commands, and turns a command off where it does not apply (B-168, B-135). The life of a document in the three apps: new from the chooser, open, save in ODS and ODP of Desk's own, versions, Move To, Export To, print, password. Settings, Help, the dialogs and the popovers. What the surveys found in the window of each app (B-128, B-151, B-152, B-153). It took 5 of its 28 days | 31 | 5 |
| **C2** Shared: canvas and objects | Objects on a page, a sheet and a slide, drawn and edited by one canvas (B-170): select, move, resize, rotate and arrange; guides and rulers; shapes, lines, images, the image gallery, movies, sound and equations; the shape library by category with My Shapes (D-052); groups and objects of different kinds selected together; the accessibility tree of the canvas (B-107). What the survey of Pages found in the objects (B-124). It took 3 of its 24 days | 44 | 3 |
| **C3** Shared: text and comments | The text editor wherever text is: a body, a text box, a shape, a cell (B-169). Fonts, paragraph, character and list styles, lists, substitutions, spelling, Find and Replace, links, and comments held by text, a cell or an object. What the surveys found in text and styles (B-125, B-126, B-139). It took 2 of its 10 days, beside C2 | 58 | 2 |
| **C4** Shared: the table object | The table that the three apps place: the commands, bars and handles of rows, columns and cells (B-122); data formats and custom formats; conditional highlighting; the formula editor and the Functions browser; the functions of Numbers 16.0 that need no network, 238 more than the engine has (B-042, B-143); a table as large as a sheet needs (B-054, B-056) | 55 | 22 |
| **C5** Shared: charts | The 26 kinds of chart with their panes, styles and data editor (B-123); charts that read the tables of a sheet; interactive charts | 20 | 9 |
| **C6** Shared: files of other suites | What every file holds, converted once for the three apps (B-171): the objects, text, tables and charts of ODF, of iWork and of Microsoft Office leave the modules of the formats of Desk Writer | - | 4 |
| **W7** Writer: what only Writer has | The structure of a text document as the survey of Pages 16.0 found it (B-127): sections, page templates, headers, footnotes, the table of contents, the page layout document. Mail merge fields (B-130), the review bar (B-129), smart annotations and iBooks Author books (W178, W179), the templates of Desk's own (B-131), and the rows of the survey still to run on screen (B-133, B-172) | 2 | 9 |
| **T1** Tables: sheets | Sheets with their tabs and their pane, several tables on a sheet, and what the survey of Numbers 16.0 found in them (B-136) | 11 | 4 |
| **T2** Tables: cells only Tables has | Transpose, hide and show, the actual value of a cell, instant calculations, and the formula list of Numbers '09 | 11 | 2 |
| **T3** Tables: organize | Sort, quick and full filters, categories, pivot tables, search inside formulas (B-030, B-138) | 9 | 6 |
| **T5** Tables: files and print | Open `.xlsx`, `.numbers` of '09 and current; export `.xlsx`, PDF and CSV (D-053); print view; templates (B-140) | 12 | 5 |
| **S1** Slides: slides and themes | The slide navigator, layouts and themes; the views (light table, outline, slide only); the object list; dynamic backgrounds | 20 | 6 |
| **S2** Slides: media only Slides has | The soundtrack, the narration of the whole presentation, live video, and text that shrinks to fit | 4 | 2 |
| **S3** Slides: animation | The transition and build engine, Magic Move, actions, the effects of '09 kept by D-003 (B-018, B-033) | 10 | 12 |
| **S4** Slides: presenting | Play full screen and in a window, presenter display, rehearsal, recording, the links that move through a slideshow, kiosk options (B-034) | 12 | 7 |
| **S5** Slides: files and print | Open `.pptx`, `.key` of '09 and current; export `.pptx` and PDF; handouts; the guide of Desk Slides (B-154) | 11 | 5 |
| **X1** Across the apps and 1.0 | Live links of charts and tables between documents (D-002), copy and paste among the apps, comments of the existing code brought to the standard, the MCP server that lets external AI agents work in the documents of the three apps, with the tools of the command register (D-046, D-061), final parity report | 4 | 7 |

## The estimate

**About 153 working days in all, 100 of them left on 2026-12-27**, with
the apps in sequence. That puts parity at the start of April 2027. It is
between 122 and 205 days in all. The file readers and the animation
engine are the least known parts. It is an estimate of the agent, not a
commitment, and each phase corrects it when it ends.

The plan of 16 December had 135 days left: 85 for W7, 20 for Desk
Tables, 20 for Desk Slides, 3 for SA and 7 for X1. The 20 days of each
of the two apps came from 16 November, before their surveys. The surveys
then counted 2,493 rows that wait to be built in them. This plan prices
those rows, and it builds what the apps share once.

| Days | Where they go |
| --- | --- |
| 45 | C1 to C6. They were 97: 76 of the 85 days that W7 had for Desk Writer, and 21 more to make each component serve the three apps. C1 took 5 of its 28 days, from 18 to 22 December. C2 and C3 went side by side and took 5 of their 34, from 23 to 27 December |
| 9 | W7, what only Desk Writer has |
| 17 | T1, T2, T3 and T5, what only Desk Tables has. They were 20 |
| 32 | S1 to S5, what only Desk Slides has. They were 20: the survey of Keynote counted 181 rows of animation and 104 of the slideshow, and the engine of `desk-anim` is not started |
| 9 | SA and X1. SA took 2 of its 3 days, on 18 and 19 December |

Built app by app, at the rate W7 priced the rows of Pages, the 2,493
rows of Numbers and Keynote would take about 140 days in place of the
70 that C1 to C6 add and T and S keep. That figure is a projection of
the agent from one rate, and nothing measured it.

How the estimate got here: 86 days on 16 November; 8 more for RV on 24
November; 1 for K1 and 3 for SA on 9 December; 4 for the MCP server on
15 December (D-046); and 85 for W7 on 16 and 17 December; 1 fewer when
SA ended on 19 December, 23 fewer when C1 ended on 22 December, and 29
fewer when C2 and C3 ended on 27 December. The
[project log](project-log.md) breaks them down entry by entry. The three
phases took about a sixth of their days. Each of the next ones keeps its
estimate until it ends, so parity can come sooner than this says. The dashboard kept 86 days as the plan while the
phases already added up to 176, so its forecast of February 2027 was
stale. `docs/dashboard/forecast.tsv` now follows this page.

## Out of scope, kept on record

79 rows of the inventory are out of the phases. Some need AI, an online
service or a payment (D-004). Some are exports other than ODF, Microsoft
Office, PDF and EPUB (D-019). The others are tied to Apple platforms
(D-005). They keep their rows and their reason. Taking one back in is a
new decision in [decisions.md](decisions.md).

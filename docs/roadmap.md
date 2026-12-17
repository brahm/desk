# Roadmap

The implementation plan for the target of [goals.md](goals.md), written on
2026-11-16. It replaces the plan of phases 1 to 11 per app that aimed at
iWork '09. The `phase` column of [`docs/inventory`](inventory/README.md)
gives every feature its phase; that first assignment is by area and is
refined row by row when a phase starts.

## How a phase runs

1. At the start, list the rows of the inventory in the phase, and for
   each one the rows of the parity matrix that test it. Write the missing
   matrix rows. Specify the ODF extensions the phase needs in
   [odf-extensions.md](odf-extensions.md).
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
   is told.

## Where Desk is

Read on 2026-11-16 at commit `a0e5ca5`, by the new target: of 494 features
in scope, 62 are done and need no second look. Writer has its text engine,
structure, writing tools, objects, tables and charts; Tables and Slides
have a window and engines that the apps do not use yet.

## Phases

```mermaid
flowchart LR
    R[R · Replanning] --> B1[B1 · Common base]
    B1 --> W1 --> W2 --> W3 --> W4 --> W5 --> W6 --> W7
    W7 --> T1 --> T2 --> T3 --> T4 --> T5
    B1 --> S1 --> S2 --> S3 --> S4 --> S5
    W7 & T5 & S5 --> X1[X1 · Across the apps and 1.0]
    W2 -. paused for .-> RV[RV · Code review] -. back to .-> W2
```

The three app tracks can run side by side after B1. The estimate counts
them one after the other.
Since 16 December, Desk Tables starts after W7 (D-049): W7 closes
what the survey of Pages 16.0 found in Desk Writer before the next app
begins.

On 24 November the owner paused W2 after pull request 200 for **RV**, a
review of all the code written so far for bugs and optimizations, before
any phase goes on (D-027). W2 resumes where it stopped when RV ends. RV
runs in six batches ordered by risk: the file readers (iWork '09, ODF
and the filters), formulas and tables, the document model, text, layout
and drawing, the interface, and a pass across the crates. Each batch
opens with a report of findings in [`review-rv/`](review-rv/README.md) and
ends in a pull request whose fixes each come with a test.

RV ended on 24 November, with its six batches merged (pull requests 202
to 207) and the last row it left for the owner, B-061, decided as D-031.
W2 resumed the same day.

| Phase | What it delivers | Inventory rows | Estimate (days) |
| --- | --- | --- | --- |
| **R** Replanning | Goals, decisions, backlog register, inventory, window proposals, ODF catalogue, architecture, this roadmap, contributor guides | - | In progress |
| **B1** Common base | The M+ window in the three apps (the format bar and the bottom bar give way to the Format pane and overlays; documents in tabs; sheet switcher); automatic saving and versions in place of the recovery draft; the reference cases redone on iWork 15.4, except those of features only iWork '09 has, which stay on the Lion virtual machine (D-020); the 20 rows left from the old Writer phase 7 (B-001); full definitions of the 43 existing extensions (B-008); the secondary scenes of the mockups (B-003); matrices and `docs/interface` rewritten for the new target (B-006) and translated to English (B-009); README, site and metainfo (B-007) | 51 | 7 |
| **W1** Writer: to the behaviour of 15 | Text, styles, paragraphs, view and table features that exist as in '09 and now follow 15.4, keeping what the '09 did (D-003) | 28 | 4 |
| **W2** Writer: review | Comment threads with replies, tracking of changes including format and table cells, markup views, the review pane | 8 | 3 |
| **W3** Writer: structure and templates | Page templates, placeholders, live table of contents, bookmarks, mail merge with preview, text and page layout documents | 9 | 3 |
| **W4** Writer: objects and charts of 15 | Shape library, combining and drawing shapes, image gallery, captions, 3D objects, audio recording, new chart types, interactive charts | 20 | 4 |
| **W5** Writer: files | Open `.docx`, current `.pages` (D-011) and LibreOffice ODT in full; export `.docx`, PDF and EPUB from the window; print; password | 19 | 6 |
| **W6** Writer: finish | Help, right-to-left and vertical text, accessibility pass, translations | 3 | 5 |
| **W7** Writer: the survey of Pages 16.0 | What the survey of 16 December found absent or different in Desk Writer (B-122 to B-134, D-049): the commands, bars and handles of tables; charts, objects, text, styles and the structure of the document; a context menu for each object; settings; templates of Desk's own; the right click that ends the app; the rows not checked on screen; smart annotations, iBooks Author books and Move To (W178 to W180); the nine rows that W6 left open (B-107, B-112, B-114 to B-120, D-050); the commands turned off where they do not apply (B-135); and the export, print and page setup dialogs (B-151) | 3 | 85 |
| **T1** Tables: sheets and files of its own | ODS read and written; cells connected to the table, formula and chart engines; several tables on a sheet | 33 | 4 |
| **T2** Tables: cells and formulas | Formats and cell controls, the function browser, the functions of 15.4 that need no network, arrays that spill, the formula list of '09 | 32 | 4 |
| **T3** Tables: organize | Sort, quick and full filters, categories, pivot tables, search inside formulas | 12 | 3 |
| **T4** Tables: charts, text and objects | Chart types and styles of 15, and the text and object features shared with Writer | 52 | 4 |
| **T5** Tables: files and print | Open `.xlsx`, `.numbers` of '09 and current; export `.xlsx`, PDF and CSV (D-053); print view; templates | 26 | 5 |
| **S1** Slides: presentations and themes | ODP read and written; themes, masters and layouts; the check of what Slides inherits from Writer (B-002); views | 36 | 4 |
| **S2** Slides: text, objects, media | The text, object, sound and video features, shared with Writer and new in 15 | 58 | 3 |
| **S3** Slides: animation | The transition and build engine, Magic Move, the effects of '09 kept by D-003 | 9 | 5 |
| **S4** Slides: presenting | Play full screen and in a window, presenter display, rehearsal, recording, links and kiosk options | 12 | 3 |
| **S5** Slides: tables, charts, files, print | Tables and charts on slides; open `.pptx`, `.key` of '09 and current; export `.pptx` and PDF; handouts | 25 | 5 |
| **RV** Code review | The code of every crate read for bugs and optimizations in six batches (D-027): panics on malformed files, data lost on the way in and out, wrong results, undo, performance, leaks in the interface, duplicated code; each fix with a regression test; the risk lints of the format libraries on in the CI (D-028) | - | 8 |
| **K1** Project kit | The agent project kit adopted (D-035): its rules in one `AGENTS.md`, its skills, hooks, checks and records; the inventory in its columns under `docs/inventory/`; its dashboard at `/painel/` and in the owner's Artifact | - | 1 |
| **SA** Security audit | The audits the kit runs when it is adopted (D-037): `ponytail-audit` and a standard `security-audit`, starting with the code written after RV (W3 to W6) and the file readers, each finding fixed with a test or kept in `docs/security/` | - | 3 |
| **X1** Across the apps and 1.0 | Live links of charts and tables between documents (D-002), copy and paste among the apps, comments of the existing code brought to the standard, the MCP server that lets external AI agents work in the documents of the three apps (D-046), final parity report | 3 | 7 |

**Estimate: about 86 working days with the apps in sequence**, which puts
parity in early February 2027. It is between 68 and 108 days depending on
the file readers, which are the least known part. It starts from the
estimate of 2026-11-16, about 50 days at the pace of the first 17 days
of the project. To that it adds what the estimate did not count: the
change of window, the readers of current iWork and of Numbers and
Keynote '09, the Office filters for three apps, the reference cases
redone on 15.4, and the documentation. On 24 November it gained the 8
days of RV, the code review (5 to 10). On 9 December it gained the day
of K1, the adoption of the project kit, and the 3 of SA, the security
audit that follows it (D-037). On 15 December it gained the 4 days of
the MCP server, which entered the scope with the review of iWork 16.0
(D-046). On 16 and 17 December it gained the 85 days of W7: 6 for the three
items that D-048 brought into the scope, 17 for what the survey of
Pages 16.0 found absent or different in Desk Writer (D-049), 5 for
the nine rows that W6 had left open (D-050), 3 for what the state
of the menus by selection added to the survey, 4 for the controls
that the panes show by option, 4 for the 26 kinds of chart, 3 for
the movie, the sound and the image gallery, 1 for the state of the
menus with those objects selected, 5 for the dialogs and popovers,
5 for the footnote, the table of contents, the comments sidebar
and the group, 8 for the page layout document, the equation on
the page, the threads of text boxes and the state of the menus with
tables, 10 for the custom format of cells, the Replace Fonts
sheet and the shape library by category, 4 for the shapes
that Desk draws where no set under a free licence has an
equivalent (D-052), and 10 for the pane and the menus with
objects of different kinds selected together, Mask with
Selection, the menus of the tokens of the custom format, My
Shapes, the page templates made from a page and the threads
of text boxes. It is an
estimate, not a commitment, and each phase corrects it when it ends.

## Out of scope, kept on record

79 rows of the inventory are out of the phases. Some need AI, an online
service or a payment (D-004). Some are exports other than ODF, Microsoft
Office, PDF and EPUB (D-019). The others are tied to Apple platforms
(D-005). They keep their rows and their reason. Taking one back in is a
new decision in [decisions.md](decisions.md).

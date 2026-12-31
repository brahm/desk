# Lessons

What went wrong in Desk, and the guard that now prevents it.
The rules of [AGENTS.md](../AGENTS.md) were born this way: a complication
or a failure that the owner caught became a rule. This page keeps that
going without the owner having to write the rule.

A row is added when the owner corrects an agent or has to repeat an
instruction, when a check or a review catches what a rule should have
prevented, when the same mistake happens twice, or when work is redone
because something was not specified.

## The register

| Id | Date | What went wrong | Cause | Guard | Status |
| --- | --- | --- | --- | --- | --- |
| L-001 | 2026-12-09 | The kit's gate, which refuses a pull request with no review recorded, would not have run in the cloud threads of Desk, where pull requests are opened with `gh api repos/OWNER/REPO/pulls` and marked ready with `gh api .../ready_for_review` | The gate only knew `gh pr create` and `gh pr ready` | `pr_api_call` of `scripts/review.py` also stops those calls of `gh api`, and `scripts/test-review-gate.py`, run by `scripts/check-all.sh` and the CI, keeps it doing so | in template (kit 2.0.4) |
| L-002 | 2026-12-12 | Updating the kit from 1.23.3 to 2.0.1 replaced Desk's own changes to files of the kit: the actions pinned to a commit in checks.yml and review.yml, the gate of gh api in scripts/review.py (L-001), and it added .github/workflows/dashboard.yml, whose deployment to GitHub Pages would replace Desk's website | From 2.0 an update copies every file of scripts/ and .github/ from the template; the project's changes survive only in the project block of AGENTS.md, project-checks.sh, project.yml and the files given once | The kit took it in 2.0.3 and 2.0.4: scripts/update-kit.py merges in three ways and keeps what the project fitted, leaves out a dashboard.yml beside a workflow that deploys Pages, keeps the gate of gh api, and hashes the blobs of the change in the fingerprint; scripts/test-review-gate.py still checks the gate here | in template (kit 2.0.3 and 2.0.4) |
| L-003 | 2026-12-17 | The forecast of the dashboard stayed at 86 days from 9 to 17 December while the phases of the roadmap grew to 176, so the dashboard showed parity in February 2027, three months early | docs/dashboard/forecast.tsv and the table of phases of docs/roadmap.md are written by hand, and nothing compared them when a pull request added days to a phase | ci/check-forecast.py, run by scripts/project-checks.sh: fails when days_likely is not the sum of the days of the table of phases | guarded |
| L-004 | 2026-12-17 | The CI refused pull request 453 for the prose of its commit messages after the local checks had passed | scripts/check-all.sh checks the pages a change touches, and only checks.yml read the commit messages, without their trailers | scripts/project-checks.sh reads the commit messages of the branch the way checks.yml does, before the push | guarded |
| L-005 | 2026-12-19 | The UI test of AC-10 read the state CHECKED of the Sidebar button, which GTK 4 never gives a toggle button, so its check that the button was not pressed always passed | AT-SPI gives a GTK 4 toggle button the state PRESSED; CHECKED belongs to check boxes, switches and grouped toggles, and a check that only asks for an absent state cannot fail | tests/ui/narrow.py compares the pressed state with the pane both ways at each width, so a state that is never reported fails at 1280 px in Desk Slides | guarded |
| L-006 | 2026-12-20 | A reading on the Lion VM opened the resources of Keynote and added a file to it to reach a sheet no menu opens | The task asked where the sheet opens from, and named no limit on how to look | Rule 31 of AGENTS.md and docs/brain/lion-vm.md say a reading is of what the screen shows | guarded |
| L-007 | 2026-12-21 | Row W028 of the inventory was done although no app showed or changed the information of a document, and Set Password of W026, also done, closed Desk Writer and Desk Slides | The items done before scripts/check-evidence.py are excused from evidence, and the tests of the two rows read files or opened them, and never ran the command in the app | tests/ui/keeps.py runs both commands in the three apps, and B-255 runs the rest of docs/inventory/legacy.txt in part 13 of C1 | guarded |
| L-008 | 2026-12-22 | The tab of the document in the print dialog, with Print Comments and Print Page Backgrounds, never showed, though W034 was done and the survey of Pages called its two rows the same | The binding of GTK drops the widget before the dialog takes it, and the two rows were judged by reading the code, not by opening the dialog | tests/ui/exports.py opens the print dialog and looks for the tab, and B-261 runs on the screen the other rows judged by the code alone | guarded |
| L-009 | 2026-12-22 | Ctrl+Shift+] and Ctrl+Shift+[, Bring to Front and Send to Back, never worked, though the survey of Pages called the rows the same | With Shift the keyboard sends the symbol above, { and }, and GTK looks for that one; the keys were checked in the list and never pressed | problems() in crates/desk-ui/src/commands.rs refuses a key of Shift and a symbol, and tests/ui/windows.py presses the two | guarded |
| L-010 | 2026-12-22 | The samples of the object styles touched the list above them in the approved mockups | Libadwaita puts what is no row right under the list of a group, and the group of the mockups added no space | kit.group of docs/interface/mockups gives 12 px to what is no row under a list, in every scene | guarded |
| L-011 | 2026-12-22 | A screen reader found no number in the Inspector of Desk Tables and in the default font size of the Preferences | Libadwaita 1.10 gives its spin row the role Presentation, with which GTK leaves out the row and all in it, and no test looked for the numbers | clippy.toml refuses adw::SpinRow outside desk_ui::spin_row, which gives the row a role, and tests/ui/tables.py reads the rows and the columns as a screen reader does | guarded |
| L-012 | 2026-12-22 | A function put between another function and its doc comment took that comment. The review of pull request 539 found one in view.rs, and fourteen more were in the code already | An edit inserted the new function just before the line of the old one, below its comment; the compiler accepts two comments as one | ci/check-comments.py, run by scripts/project-checks.sh: two doc comments that run into each other fail | guarded |
| L-013 | 2026-12-23 | The program stopped with a memory error, about once in a hundred times, when a movie or a sound that had just played was let go: the player of GStreamer reported from its own thread while it went away. The probe that finds the poster frame hid it, because it never let go of its player and kept the file in memory | GTK gives no word when the player under a media stream has nothing more to report, and a drop of the stream ends it at once | crates/desk-ui/src/playback.rs has a player that ends with its threads, so nothing waits any more (L-014) | guarded |
| L-014 | 2026-12-24 | The guard of L-013 kept a player one second more, and the program still went down in about one test run of four hundred. The first player written in its place, over playbin3, stopped for good as often | GTK drops its GstPlay just after it tells it to stop, and the thread of GstPlay stops later, with a player already freed: no wait of Desk is long enough. GStreamer 1.28 has a race of its own in playbin3 | crates/desk-ui/src/playback.rs plays over playbin and waits for its threads as it goes; the test l014_a_player_goes_at_once_whatever_it_does opens and drops forty players in every state, and was run 168 times in a row before it was trusted. Clippy refuses gtk::MediaFile and gtk::Video (clippy.toml) | guarded |
| L-015 | 2026-12-27 | Choosing the part of a chart whose text the Chart tab shows, or one of its data sets, stopped the app for good | The row filled its list again when it told of a choice, with a new model that told of another choice, and so on. No test made a choice in those lists | clippy.toml refuses gtk::DropDown::set_model outside ComboRow::set_names of desk_ui::rows, which fills a list only when its names change; t121_a_choice_in_a_list_of_the_chart_stays chooses in those lists | guarded |

| Column | Meaning |
| --- | --- |
| `Id` | `L-` and a number of at least three digits, never reused |
| `What went wrong` | The event, in one sentence, without blame |
| `Cause` | Why it could happen: no rule, an unclear rule, a rule nobody applied, something not specified |
| `Guard` | What now prevents it, and where: the check, the skill, the rule or the page |
| `Status` | `open` (no guard yet), `guarded` (the guard is in this project), `proposed` (worth taking to the template), or `in template` with the pull request that took it there |

## Choosing the guard

Take the first of these that would have caught the problem:

1. **A check** in `scripts/` that `scripts/check-all.sh` and the CI run.
   It costs nothing when it passes, and it cannot be forgotten.
2. **A line in the skill** that runs at that moment.
3. **A sharper wording** of a rule that already exists in AGENTS.md.
4. **A new rule** in AGENTS.md, only when none of the others can do it.

A default of design or of code goes in [engineering.md](engineering.md).
AGENTS.md is read at the start of every session, so it stays short: when
a rule needs detail, the detail goes to a page of `docs` or to a skill.

## Taking a lesson to the template

A lesson that would help any project, not only this one, gets the status
`proposed`, and the owner is told. The `update-from-template` skill says
how it travels to the template this project was made from
([kit.md](kit.md)).

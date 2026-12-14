---
name: close-task-set
description: Use at the end of every set of tasks (a pull request, a phase or a thread of work), before the last commit and the final report. Reviews the change, updates the inventory, backlog, dashboard, project log and HISTORY.md, runs the checks, then reports to the maker.
---

# Close a set of tasks

Keep the records current before the last commit. They are the inventory,
the backlog, the decisions and the pull request. HISTORY.md and the
project log are built from the pull request. All are kept for the whole
life of the project.

1. Review your own change with `open-code-review`, on the whole
   change against the main branch, once it is committed, when
   `python3 scripts/review.py classify` says it needs a local review
   (with the automatic review on, a small change that touches nothing
   sensitive goes without it, unless the maker asks). Fix every
   critical and high finding and every medium one whose fix is safe, or
   move it to the backlog with its reason (`scripts/kit.py defer`), and record the
   review (`scripts/review.py record`); a hook refuses `gh pr create`
   until then when the change needs it. Review its security with `security-review`, which
   prevails on security. A shortcut you took has its `shortcut:` comment
   with a trigger (`ponytail-debt`).
2. Inventory: set the status of every row you touched
   (`docs/inventory/*.tsv`). Done means `status` Done and `review` `-`,
   and only after `validate-against-reference`:
   `python3 scripts/kit.py done F-nnn` sets both and says where its
   evidence is. Leave the phase in `phase`.
3. Phases: update `docs/dashboard/phases.tsv` if a phase started
   (`in-progress`, `started` = today) or ended (use `close-phase`).
4. Backlog: every unfinished piece has a row (`scripts/kit.py defer`); rows you
   finished are `done` with `closed_by`, and their `TODO(B-nnn)` comments
   are gone. A problem you noticed outside the task has a row, not a fix.
5. Lessons: if the maker had to correct something, or a mistake
   repeated, it has a row and a guard (`scripts/kit.py lesson`).
6. Second Brain: the notes of the subjects you touched still say the
   truth, and what this work taught is written (`update-brain`).
7. Dashboard: it reads its history from git. If the scope changed,
   `python3 scripts/dashboard.py --check` names the command that records
   why. The maker may have a hosted page (`docs/dashboard/README.md`).
   Then build it (`--artifact _site/dashboard.html`) and publish it at
   the same address; never create a second page.
8. Decisions: each one taken or replaced goes through
   `scripts/kit.py decide`. Add it to the decisions of the project log,
   with its reason and consequences.
9. The pull request is the record. Its title becomes the line of
   HISTORY.md: one change, in plain words for a visitor. Its description
   becomes the entry of the timeline: what changed, the decisions, what
   was left undone and where it went. Merge it with squash. Run
   `python3 scripts/records.py` to bring both files up to date with main.
10. Checks: run `scripts/check-all.sh` once, after the records. Report
    failures as they are; never loosen a test to pass.
11. Automatic review: once the pull request is open, read the comment
    of `.github/workflows/review.yml` and record it for the dashboard
    (`python3 scripts/review.py record --ci <PR>`). Fix what is critical,
    high or medium, or answer in the pull request why a finding is wrong;
    a low one not taken that is worth keeping goes to `scripts/kit.py defer`.
12. Main moved? When another pull request was merged while yours was
    open (yours shows a conflict), merge the main branch into yours with
    git. The registers join by themselves (`.gitattributes`). An id the
    checks find twice is a row both changed: keep the right one. Or it is
    a number both took: give yours the next free one, and change where
    you cited it. Run `scripts/records.py` and `scripts/check-all.sh` again
    and push.
13. Report with `report-to-maker`, with the verdict of both reviews.

The prose of steps 6 and 8, the commit messages and the pull request
pass `scripts/check-prose.py` (`--stdin` for a message); see `fix-prose`.

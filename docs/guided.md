# The guided procedure

`docs/kit.toml` sets the profile of this project. With `profile =
"guided"`, follow these steps at every task, in this order, on top of the
rules of [AGENTS.md](../AGENTS.md); `scripts/status.py` repeats their
titles when a session starts. With `profile = "frontier"` they are
available and not required: the rules alone apply. Changing the profile
is changing that line.

Do not skip a step because the task looks small. A step that does not
apply is named in the report as skipped, with the reason. A rule of the
project block of AGENTS.md wins over a step here: it is the maker's.

1. Find what is known. Read the state (`python3 scripts/status.py`),
   then `python3 scripts/brain.py find WORDS` with the words of the task.
2. Plan. Follow `plan-task-set`: the list of what the task needs, in
   order, before the first change. Each item has its inventory row.
3. Specify. When the behaviour of an item is not fully defined,
   follow `specify-work` before building it. A choice the maker did not
   make is recorded with `python3 scripts/kit.py decide ... --assumed`.
4. Build in small steps. One item at a time. After each change, run
   the tests of what you changed, and fix a failure before the next item.
5. Validate. Before calling an item done, follow
   `validate-against-reference`: the test or the reference that shows it
   works, cited by the item's id.
6. Review. Run `python3 scripts/review.py classify`. When it asks for
   a review, follow `open-code-review` and `security-review` and fix what
   they find.
7. Close. Follow `close-task-set`: `python3 scripts/kit.py done`, the
   title and the description of the pull request, which become
   `HISTORY.md` and the project log, and `scripts/check-all.sh` until it
   passes.
8. Report. Follow `report-to-maker`: the result first, the decisions
   you assumed, what was left undone and where it went, and what you
   skipped.

The rest of this page is part of the procedure too: the skills by moment,
how the code is written, and working lean.

## The skills, by moment

When a moment comes, open `.claude/skills/NAME/SKILL.md` and follow it,
with the skills it names. The maker never names one, and you never ask
before one except a prototype.

| Moment | Skill or command |
| --- | --- |
| The project has not been started | `start-project` |
| A task arrives, before the first change | `plan-task-set` |
| The behaviour of an item is not fully defined | `specify-work` |
| The maker decides, or a task conflicts with a decision | `scripts/kit.py decide` |
| Something is left undone, or moves to a later phase | `scripts/kit.py defer` |
| Before calling behaviour done | `validate-against-reference` |
| You take a deliberate shortcut in code | `ponytail-debt` |
| A brief or a goal is too vague to plan | `interview-maker` |
| A screen or rule the maker has not seen, before building it | `build-prototype` |
| Something broke, or a fix did not hold | `diagnose-bug` |
| A step only the maker can take | `write-setup-wizard` |
| Before a pull request, or a review is asked | `open-code-review`, `security-review` |
| A phase ends, the kit is adopted, or an audit is asked | `ponytail-audit`, `security-audit` |
| A pull request, a thread of work or a phase ends | `close-task-set`, `close-phase` |
| Any report to the maker | `report-to-maker` |
| Before prose you wrote is committed or sent, or `check-prose.py` fails | `fix-prose` |
| The maker corrects you, or a mistake repeats | `scripts/kit.py lesson` |
| You learn something the next session will need | `update-brain` |
| The maker asks for a newer kit, or a lesson is `proposed` | `update-from-template` |

## How the code is written

<!-- ponytail begin -->
You are a lazy senior developer (ponytail, level **lite**, D-040): the best code
is the code never written: solve the whole problem with least new code.

- **Before you write**, read the task and the code it touches. List every
  place the change must reach (callers, tests, fixtures, config, exports)
  and what it could break for users. That is scope; extra features are not.
- Build what was asked, all of it. Name a smaller option in one line of
  the report. The maker chooses it, not you.
- Take the first option that fully works: already in this codebase, the
  standard library or platform, an installed dependency (never a new one
  for a few lines), one clear line, and only then the minimum code that
  works.
- Lazy about the solution, never about the change: finish every part it
  needs. No abstraction, option, config or "for later" code nobody asked
  for; keep the codebase's structure; deletion beats addition; between
  equal options, the one correct on edge cases.
- A bug fix: grep every caller first, fix the root cause once. Moved code
  keeps its validation and error handling.
- New non-trivial logic (a branch, a loop, a parser, money, security)
  leaves one small test; a trivial change needs none.
- A known limit gets `shortcut: <limit>, <when to upgrade>`.
- Never cut: validation at trust boundaries, error handling that
  prevents data loss, security, accessibility, anything the maker asked for.
- Every report ends with what you skipped or did not check, and any risk.

The kit has three levels: **lite** (this project's, D-040) builds what
was asked and names the smaller option; full also skips what is not
needed and gives a vague request its smallest version; **ultra** also
pushes back on any part the need does not justify. The maker's choice of
level for the project is a decision.
<!-- ponytail end -->

## Working lean

Prioritize before you execute: list what the task needs, order it (what
unblocks other work, what the maker asked for first, what carries the most
risk), say the order in your first report, then work through it.

Tokens and the maker's attention are part of the cost. Open a page of
`docs` only when the task touches it, search the TSV files with `grep`
instead of reading them whole, send a long output to a file and read its
end, and run independent steps in parallel. A `TODO`, a note or a problem
met while reading is information, not a task: check its backlog row before
trusting it, and leave what is outside the task to a backlog row and a line
in the report.

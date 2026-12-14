---
name: close-phase
description: Use by itself when a phase of the roadmap is about to end - its last item is done (the state report says so), close-task-set reaches a phase that ended, or the maker asks to close it. Works its backlog to zero, runs the closing checks, marks the phase done, corrects the forecast, looks at the lessons and the template, and tells the maker what moved.
---

# Close a phase

A phase ends with its backlog at zero.

1. List the open backlog of the phase: rows of
   `docs/backlog/deferred.tsv` with `status` open and `to_phase` this
   phase or `end-of-phase`. Also list the phase's inventory rows not done.
2. Work them, in priority order (`plan-task-set`). Each one done gets
   `status` done and `closed_by`.
3. What still cannot be done moves to a named later phase, with a new
   reason; never `end-of-phase` again. Tell the maker each item and its
   new phase.
4. Audit and read the ledger. Run `ponytail-audit` on the whole
   repository: what must be fixed in this phase is worked like step 2,
   the rest becomes backlog rows of a named later phase. Read
   `python3 scripts/ponytail.py debt` (`ponytail-debt`): a shortcut whose
   trigger the project has reached becomes a backlog row.
   Then run `security-audit` in full audit mode, with the profile and
   scope of [docs/security](../../../docs/security/README.md) (`standard`
   on the whole repository for a phase named `Security audit`, with its
   HTML report), and `python3 scripts/security.py record <output-dir>
   --moment "phase <PHASE>"`. Its findings are worked like step 2: critical and high in
   this phase, the rest by the rules of that page.
5. Run `python3 scripts/check-backlog.py --phase <PHASE>` and
   `python3 scripts/security.py check --phase <PHASE>` (both must pass)
   and `scripts/check-all.sh`.
6. Mark the phase done in `docs/dashboard/phases.tsv` with `ended` =
   today, and set the next phase to `in-progress` if work on it starts.
7. Correct the estimate: the real days of the phase against its
   estimate. Update `docs/roadmap.md` and, if the total changes,
   `docs/dashboard/forecast.tsv`; say so in the project log.
8. Ask the maker about the assumed decisions of the phase: list the
   rows of `docs/decisions.md` still `Current (assumed, not contested)`,
   in one message, so that each is confirmed or replaced.
9. Look back. Give every `open` row of `docs/lessons.md` its guard
   (`scripts/kit.py lesson`), and take the lessons marked `proposed` to the
   template (`update-from-template`). If the template has a newer version,
   say so in one line: taking it is the maker's choice.
10. Finish with `close-task-set`.

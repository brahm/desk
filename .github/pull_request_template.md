## What this changes

<!-- The result first, in one or two sentences, in plain words. -->

## Inventory rows and decisions

<!-- The rows of docs/inventory this covers (F-001, F-002), their pages in docs/specs, and the decisions it follows (D-003). -->

## Decisions assumed

<!-- What nobody specified and was settled to keep working, each with its id (D-014, assumed), for the maker to confirm or replace. Write "None" if none. -->

## How it was tested

<!-- The tests added or run, scripts/check-all.sh, and the check against the reference (docs/verification.md). Say what was not run. -->

## Risk of merging

<!-- Can a revert undo it (a two-way door), or not: a migration or deletion of data, a release, a change something outside relies on (a one-way door)? If it is wrong, what breaks and for whom? -->

## Left undone

<!-- Each item left undone or moved to a later phase, with its backlog row (B-nnn) and the phase it moved to. Write "Nothing" if nothing. -->

## Records updated

- [ ] Inventory rows and `docs/dashboard/phases.tsv`
- [ ] `docs/backlog/deferred.tsv` (and `scripts/check-backlog.py` passes)
- [ ] The title, one change in plain words: it becomes the line of `HISTORY.md`
- [ ] This description: it becomes the entry of the project log (`scripts/records.py`)
- [ ] `docs/decisions.md`, if a decision was taken or assumed
- [ ] `docs/lessons.md`, if the maker had to correct something

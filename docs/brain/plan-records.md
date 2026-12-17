# How the records of the plan follow each other

> The phase of a feature is written once, in its row of the inventory. The surveys, the matrices, the roadmap and the forecast are brought from it, some by a script and some by hand, in the order below (D-060).

Tags: plan, roadmap, inventory, surveys, matrices, forecast, shared-functions
Updated: 2026-12-17

## What we know

- A function shared by two or three apps has one row of
  `corpus/shared-functions.tsv`, and its `phase` is a component phase,
  C1 to C6. An inventory row takes the phase of its function, unless
  one app alone has that part of it. `corpus/inventory/shared.py` gives
  each row of a survey its function by rules; the first rule that
  matches wins, so a new rule goes above the wider ones.
- The `phase` column of `corpus/numbers-survey.tsv` and
  `corpus/keynote-survey.tsv` is not written by hand. It is the phases
  of the inventory rows the row cites in `rows`, in the order cited,
  each once, and `-` for a row out of scope. When inventory rows change
  phase, the column is made again from them. The survey of Pages has no
  such column.
- A matrix row added by a survey of 16.0 (`PXV`, `NXVI`, `KXVI`) names a
  phase of the roadmap: the phase most of its inventory rows have. Two
  rows that no row of a survey cites were set by hand, PXV-33 and
  PXV-47. A
  test of `desk-testkit` fails when a matrix row names a phase the
  roadmap table lacks. The older rows keep the numbers of the plan
  before 2026-11-16.
- The dashboard fails when the inventory names a phase the roadmap table
  lacks, or `docs/dashboard/phases.tsv` and the table differ. It warns
  when the count of rows in the table is not the count of the inventory.
- The forecast is `today + days_likely × share left`. The share left is
  measured in the days of the roadmap table, so `days_likely` of
  `docs/dashboard/forecast.tsv` has to be the sum of those days. Nothing
  checks that: from 9 to 17 December the file said 86 while the table
  added up to 176, and the dashboard showed February 2027. The days are
  added to the date as calendar days.
- A phase with track `-` in `phases.tsv` holds back every phase with a
  track that comes after it in the table. That is how SA and C1 to C6
  come before W7, the phases of Desk Tables and those of Desk Slides.
- `corpus/code-validation.tsv` is written whole by
  `corpus/inventory/shared.py --write`. Its marks follow the function
  `mark_of` of that script.

## Why it is so

D-058 asks that shared functions be built once, and D-060 put their
phases before the phases of the apps. The plan was redone on 2026-12-17,
and this note keeps what that work had to find out about the records.

## Related

- [iWork 16.0](iwork-16.md)

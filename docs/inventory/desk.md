# The inventory of Desk

What Desk's inventory adds to the kit's [README](README.md), which an
update of the kit replaces. This page is the project's own.

Each file of this directory is one track, one app of Desk:
`writer.tsv`, `tables.tsv` and `slides.tsv`, named in
`docs/dashboard/config.toml`. They list, feature by feature, what Desk has
to do under the target set on 2026-11-16 ([goals.md](../goals.md)). They
come from the three reports that compared iWork '09 with iWork 15.4. Each
app also has nine rows for the file formats Desk reads and writes.
[`corpus/inventory/build.py`](../../corpus/inventory/build.py) holds the
rules that made them. It uses the columns they had before D-035 moved
them here: `feature` for `item`, `status_in_desk` for `status`, and
`Engine ready` for `Started`.

<!-- prose: ok: a table of columns, one definition per cell, as in the kit's README -->
| Column | Meaning |
| --- | --- |
| `id` | `W`, `T` or `S` and a number, never reused; the same ids as the reports of 2026-11-16 |
| `area` | The area of the report the item belongs to |
| `item` | The feature, in one sentence |
| `in_iwork` | Whether the feature is equal, different, only in '09, only in 15 (the current iWork up to 15.4) or only in 16 (new in 16.0) |
| `target` | What Desk follows: 15.4; the '09 in the form of the 15; 15.4 plus what the '09 did; equal in both; 16.0 for what came with it; or a decision of the project. The target is 16.0 since D-045, and 16.0 changed nothing that the rows with 15.4 describe, so they keep it |
| `rule` | The decision of [decisions.md](../decisions.md) that sets the target |
| `scope` | `In`; `Out: reason` (kept on record, not built: AI, an online service or a payment, D-004; an export left out, D-019); or `Not applicable to GNOME (D-005)` and `Not applicable to this app`. Any value but `In` and `Out…` counts as not applicable |
| `status` | For a row in scope: `Done`, `Partial`, `Started` (the engine exists, the app does not use it yet) or `Missing`. Rows out of scope keep `Out of scope` or `Not applicable`, which the dashboard does not read |
| `review` | `-`, or why the status must be checked again (the target changed, the window changed with D-008, the check was not against the reference); the validation on the Mac is kept in [`corpus/mac-review.tsv`](../../corpus/mac-review.tsv) |
| `phase` | The phase of [roadmap.md](../roadmap.md) that owns the row; `done` for rows finished before the plan; `-` when out of scope |
| `note` | How the item works today, how it was checked, what is missing, or its page in [specs](../specs/README.md) |

The parity matrices the tests cite are separate files:
`corpus/matrix.tsv`, `tables-matrix.tsv` and `slides-matrix.tsv`. They
describe the reference cases. A row here names the matrix rows that test
it, when it has them.

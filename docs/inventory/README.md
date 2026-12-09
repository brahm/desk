# Inventory

Every item of the target, one row each, with its scope, status and phase.
It is the list the work is planned from, the list the tests cite, and the
source of the dashboard.

Each file of this directory is one **track**, one app of Desk:
`writer.tsv`, `tables.tsv` and `slides.tsv`, named in
`docs/dashboard/config.toml`. They list, feature by feature, what Desk has
to do under the target set on 2026-11-16 ([goals.md](../goals.md)). They
come from the three reports that compared iWork '09 with iWork 15.4, plus
nine rows per app for the file formats Desk reads and writes;
[`corpus/inventory/build.py`](../../corpus/inventory/build.py) holds the
rules that made them, in the columns they had then (`feature` for `item`,
`status_in_desk` for `status`, `Engine ready` for `Started`), before they
moved here under D-035.

| Column | Meaning |
| --- | --- |
| `id` | `W`, `T` or `S` and a number, never reused; the same ids as the reports of 2026-11-16 |
| `area` | The area of the report the item belongs to |
| `item` | The feature, in one sentence |
| `in_iwork` | Whether the feature is equal, different, only in '09 or only in 15 |
| `target` | What Desk follows: 15.4; the '09 in the form of the 15; 15.4 plus what the '09 did; equal in both; or a decision of the project |
| `rule` | The decision of [decisions.md](../decisions.md) that sets the target |
| `scope` | `In`; `Out: reason` (kept on record, not built: AI, an online service or a payment, D-004; an export left out, D-019); or `Not applicable to GNOME (D-005)` and `Not applicable to this app`. Any value but `In` and `Out…` counts as not applicable |
| `status` | For a row in scope: `Done`, `Partial`, `Started` (the engine exists, the app does not use it yet) or `Missing`. Rows out of scope keep `Out of scope` or `Not applicable`, which the dashboard does not read |
| `review` | `-`, or why the status must be checked again (the target changed, the window changed with D-008, the check was not against the reference); the validation on the Mac is kept in [`corpus/mac-review.tsv`](../../corpus/mac-review.tsv) |
| `phase` | The phase of [roadmap.md](../roadmap.md) that owns the row; `done` for rows finished before the plan; `-` when out of scope |
| `note` | How the item works today, how it was checked, what is missing, or its page in [specs](../specs/README.md) |

An item **counts as done** only when `scope` is `In`, `status` is `Done`
and `review` is `-`. When you finish an item, set `status` to `Done` and
`review` to `-`, and **leave its phase** in `phase`, so that the phase
shows its own progress.

Out-of-scope rows are never deleted: taking one back is a decision. A
row that enters the scope or leaves it gets its line in the
[scope ledger](../dashboard/README.md#the-scope-and-its-changes) in the
same change, and `scripts/check-all.sh` fails while it is missing:

    python3 scripts/dashboard.py --scope "what changed and why"

The parity matrices the tests cite (`corpus/matrix.tsv`,
`tables-matrix.tsv`, `slides-matrix.tsv`) are separate: they describe the
reference cases, and each row here names the matrix rows that test it
when it has them.

---
name: ponytail-debt
description: Use when you take a deliberate shortcut in code, when a phase closes (close-phase runs it), and whenever the maker asks what was simplified or deferred. Marks the shortcut with a `shortcut:` comment that names its limit and when to upgrade, and keeps the ledger of them so that "later" does not become "never".
---

<!-- Adapted from ponytail by Dietrich Gebert (https://github.com/DietrichGebert/ponytail), MIT licence:
     see LICENSE.txt.
     The kit runs it at a moment of its process instead of on a command. -->

# The ledger of shortcuts

A deliberate shortcut is a decision, not a debt left silent: a search in
memory that is fine for a thousand rows, an importer that reads only
UTF-8. It is written where it lives, as a comment in this form:

`shortcut: <the limit>, <when to upgrade>`

for example `# shortcut: linear search, fine below 5,000 recipes; use the
FTS index past that`. The part after the comma is the trigger: the
situation that makes the shortcut wrong. Older code may say `ponytail:`;
it counts the same.

## When you take one

- Only for a limit the expected load does not reach. A shortcut never
  cuts validation at a trust boundary, error handling that prevents data
  loss, security, accessibility, or anything the maker asked for.
- Write the comment in the same change, with its trigger. A shortcut
  with no trigger is the kind that silently rots: `scripts/check-backlog.py`
  (and so `scripts/check-all.sh`) fails on it.
- It needs no backlog row: the comment is its record. Work the maker
  asked for and did not get is not a shortcut; it goes to `scripts/kit.py defer`.

## The ledger

`python3 scripts/ponytail.py debt` lists every marker kept in git, one
line each: where, what was simplified, the limit, the trigger. The state
report (`scripts/status.py`) and the dashboard show the count.

When a phase closes (`close-phase`), read the ledger once: a shortcut
whose trigger the project has reached becomes a backlog row for the next
phase (`scripts/kit.py defer`), and the report to the maker says so. Whenever the
maker asks, give the ledger as the script prints it, ending with
`<N> shortcuts, <M> past their trigger.`

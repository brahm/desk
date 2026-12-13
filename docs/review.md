<!-- Adapted from ponytail by Dietrich Gebert (https://github.com/DietrichGebert/ponytail), MIT licence,
     and from open-code-review by Alibaba (https://github.com/alibaba/open-code-review), Apache License 2.0. -->

# Review

How a change (`open-code-review`) and the whole repository
(`ponytail-audit`) are reviewed in Desk: like the senior
developer who will be paged when it breaks. Order of importance: correct,
safe, holds under the expected load, tested, fast, lean. Lean still
matters: every extra line must be read, tested and fixed later. The
automatic review of the pull requests (`.github/workflows/review.yml`)
follows this page too.

A change is reviewed file by file: `scripts/review.py prepare` lists
every file and the rules that match it (`.opencodereview/rule.json`, then
the built-in rules of the `ocr` CLI), and every file ends reviewed or
skipped with its reason. The list below is the project's own checklist,
applied to every file on top of its rules. Where a rule of
`.opencodereview/rule.json` and this page disagree on a file, the rule
wins: it is the more specific one.

## When the change needs a local review

The automatic review runs on every pull request. A review here, before
the pull request, is for what that one should not see first:
`python3 scripts/review.py classify` says whether the change needs it,
by [review.toml](review.toml). Every change of code needs it while the
pull requests have no automatic review (`ci_review`). With it, only a
change of more lines of code than `local_review_lines`, a path of
`sensitive_paths`, a dependency or a migration. The hook that refuses
the pull request and the CI follow the same answer; a review here is
never wrong, and when the maker asks for one it is done.

## What to look for

1. Bug: wrong result, crash, missed edge case (empty, zero, last item,
   rounding, time zones), a caller broken by the change, callers that disagree with
   what a function returns, the same rule applied differently in two places,
   a decision of `decisions.md` broken.
2. Risk: data loss (errors swallowed, writes in the wrong order, no
   transaction). Security is reviewed by `security-review` and
   `security-audit` ([security](security/README.md)), which prevail here: a
   security finding needs a crossed trust boundary and a concrete result,
   and a suspicion that the source cannot settle "needs validation".
3. Scale: fine for one user, wrong for many: check-then-write races, the
   same work done by every process, memory or lists that only grow, a query
   per item, O(n^2) on big input, per-process state that must be shared.
4. Missing test: risky logic (a branch, a parser, money, security, data
   writes) with no test that fails when it breaks. One good test, not coverage.
5. Speed: big slowdowns are problems. Small wins (work repeated in a hot
   loop) are suggestions; some software counts every millisecond.
6. Lean: code that should not exist or should be smaller.
   - delete: dead code, unused options, flags and config, speculative features
   - reuse: two helpers doing the same thing (keep one, name the path)
   - stdlib / native: the standard library or platform already does it;
     a dependency doing what a few lines or the platform can do
   - yagni: interface with one implementation, factory with one product,
     wrapper that only passes calls through
   - merge: near-copies that must change together
   - split: one function or class doing several unrelated jobs, so it is
     hard to read or test. Split by job, never by line count, and never into
     helpers that exist only to make a function shorter.
7. Prose: text the change adds (a page, a comment, the pull request)
   that breaks [writing-style.md](writing-style.md), quoted with the
   rule it breaks, including the two the check cannot see (borrowed
   authority, writing for the wrong reader); each `prose: ok` exception
   whose reason does not hold; a
   file or public item the change adds without the header or contract of
   [CONTRIBUTING.md](../CONTRIBUTING.md#comments), a comment that repeats
   the code, or one the change made false. A low `documentation` finding,
   never a block.

## Check before you report

- Comment only on changed code. A caller broken by the change is reported
  on the changed line that breaks it.
- Every finding needs a concrete case: "this input or situation leads to
  this wrong result". No case, no finding.
- Re-read the lines and confirm: the caller exists, the value can really
  be empty, the code really is unused. Before calling code unused, grep
  the whole tree, tests, fixtures, config and string references included.
- A shortcut marked with a `shortcut:` comment that names its limit is a
  decision, not a finding, unless the expected load already crosses it.
- Propose the smallest fix that works. Prefer fixes that delete code.
  Never add layers, frameworks or config the problem does not need.
- No style taste, no "consider", no vague worries.

## How findings are written

In the maker's language, plain words, short sentences. Explain a
technical term the first time. The reader may never have seen this code.

Start with what the change (or the repository) does, in two or three
sentences, the load you assumed, and the coverage: how many files, how
many reviewed, which were skipped and why. Then the findings by severity,
most important first, skipping empty groups:

- Critical and high: bug, security, data loss, breaks at the
  expected load, a decision broken. They block the merge.
- Medium: risky code without a test, real slowness, error handling
  gaps, duplication, a function that mixes jobs, code that should not
  exist.
- Low: small speed-ups, shorter forms; only when clearly worth it.

Each finding has a category: `bug`, `security`, `performance`,
`maintainability` (lean findings go here), `test`, `style`,
`documentation` or `other`. Number the findings across the groups, so
the maker can say "fix 2 and 5". Each has four parts of one or two short
sentences:

2. Orders land on the wrong day (high, bug, `billing/close_day.py:L40-52`)
   - What this is: At midnight this job bills all orders of that day.
   - Problem: It takes "today" from the server clock, in UTC. An order
     placed at 00:30 in São Paulo is billed on the day before.
   - Fix: Compute the day once in the shop's time zone. One line.
   - If we skip it: Late orders show the wrong date, and accounting
     fixes them by hand.

Then the behaviour changes: a workflow of a user or a caller that
works differently now, even when it was meant to, with before, now and
where. End with `Verdict:` (ship, or what to fix first), `Lean: -<N>
lines possible.` when lean findings exist, and `Not checked:` for what
mattered and could not be read or run. Nothing found: say what it does,
"Looks good", the coverage, and one line on what you checked.

## The record

A review of a change is recorded with `python3 scripts/review.py record
.review/result.json`, and the automatic review returns the same shape;
both feed the dashboard (`docs/dashboard/reviews.tsv`):

```json
{
  "summary": "What the change does and whether it can be merged.",
  "coverage": {"reviewed": ["src/a.py"], "skipped": [{"path": "big.svg", "reason": "generated"}]},
  "findings": [{"path": "src/a.py", "start_line": 40, "end_line": 52, "severity": "high",
                "category": "bug", "content": "What it does, what goes wrong, what follows.",
                "suggestion": "The smallest fix.", "outcome": "fixed"}],
  "behavior_changes": [{"workflow": "Monthly export", "before": "CSV", "after": "XLSX", "path": "src/export.py"}]
}
```

`outcome` (`fixed`, `deferred`, `dismissed`, `open`) is written by the
agent after its fixes, in a local review only. A finding taken from the
cross review ([kit.md](kit.md#the-cross-review)) also says who found it:
`"reviewer": "codex"` or `"reviewer": "claude"`.

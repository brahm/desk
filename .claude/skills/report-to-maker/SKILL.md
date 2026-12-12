---
name: report-to-maker
description: Use when writing any report, status message, pull request description or summary for the project maker. Applies docs/writing-style.md and makes sure nothing assumed, left undone or moved is hidden.
---

# Report to the maker

The maker reads the report quickly, often hours later. Write it in the
maker's language (see `AGENTS.md`) and by `docs/writing-style.md`.

1. Outcome first, in one or two sentences: what is done, with the link
   (pull request, page, file).
2. What it depends on: what was checked and how (tests, reference),
   and anything that is a guess. Never claim a check you did not run; if
   tests fail, say which and show the output.
3. Decisions you assumed, one line each: "Assumed: <decision>
   (D-nnn), because <reason>." The maker confirms or replaces them; leave
   the line out when there is none.
4. Left undone, explicitly, one line per item: "Left undone: <item>
   (B-nnn), moved to phase <phase>, because <reason>." Write "Nothing was
   left undone" when that is true.
5. Decisions needed, if any: the question, the options, your
   recommendation and why. One question at a time.
6. Next step, at most one sentence.
7. Last, skipped and risks, one or two lines: what you skipped or did
   not check, and any risk the maker must know. Write "Nothing skipped"
   when that is true.

Style: full sentences, plain words, no arrow or dash chains, absolute
dates, numbers with their date, ids cited (F-001, D-003, B-007, #42).
Short. No replay of the work behind the result. Before sending, check the
text with `python3 scripts/check-prose.py --stdin report` (`fix-prose`).

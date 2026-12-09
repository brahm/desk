---
name: diagnose-bug
description: Use by itself when the owner reports that something is broken, throws, fails or got slow, when a test fails and its cause is not obvious, and when a fix did not hold (the same bug came back, or a first fix failed). Finds the cause through a loop that goes red on this bug before any theory, fixes it once at its root with a test that failed first, and records the cause.
---

<!-- Adapted from the diagnosing-bugs skill of mattpocock/skills by Matt Pocock
     (https://github.com/mattpocock/skills), MIT licence (LICENSE.txt). The kit runs it at a
     moment of its process; DIAGNOSIS.md beside this file is the method in full. -->

# Diagnose a bug before fixing it

An obvious bug (a typo, a wrong name, the line the error points to) needs
only rule 13 of AGENTS.md: a test that fails, then the fix. Anything else
follows these phases, in order, by [DIAGNOSIS.md](DIAGNOSIS.md). Skip a
phase only with the reason written in the report.

1. **Look for what is known**: `python3 scripts/brain.py find` with the
   words of the symptom, `docs/lessons.md`, and the backlog. A cause found
   before is in a note. `scripts/code-graph.sh path` and `explain` show
   how the entry point reaches the code that fails.
2. **Build a loop that goes red on this bug**: one command you have run
   (a failing test, a script, a request, a command with a fixture) that
   shows the owner's exact symptom, gives the same verdict every run and
   takes seconds. No theory before it exists. When only the owner can
   trigger the bug (a click, a device, an account), drive them with
   [hitl-loop.template.sh](hitl-loop.template.sh); when no loop can be
   built, say what you tried and ask for access, a log or a recording.
3. **Reproduce and shrink**: confirm it is the bug the owner described,
   then cut inputs and steps one at a time until each one left is needed.
4. **Rank three to five hypotheses**, each with the prediction that would
   prove it wrong, and show them to the owner in one message, in plain
   words, before testing; go on with your order if they are away.
5. **Probe one variable at a time**, each probe tied to a prediction. Tag
   every temporary log with one prefix (`[DEBUG-a4f2]`) so that a `grep`
   removes them all. For slowness, measure first.
6. **Fix at the root**: the shrunken case becomes a test that fails, at a
   place where it exercises the real path; then the fix, then the test
   passes and the loop of step 2 is green. If no such place exists, that is
   a finding: a backlog row (`defer-work`).
7. **Clean up and record**: no `[DEBUG-` left, no throwaway harness left
   in the code. The cause goes in the pull request and, when it can come
   back or teach the next session, in its note (`update-brain`). A bug
   that came back is also a lesson (`capture-lesson`).

Never print a secret while you diagnose: write `<REDACTED>` in its place
and quote only the lines that carry the signal.

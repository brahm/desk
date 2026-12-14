#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks which commands the review gate of scripts/review.py stops.

Usage: scripts/test-review-gate.py

The gate refuses a pull request with no review recorded. The cloud
threads of Desk open pull requests with `gh api` (docs/lessons.md, L-001),
so these cases keep it seeing those calls without stopping a mere read.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import review  # noqa: E402

CASES = {
    'gh pr create --fill': True,
    'gh api repos/brahm/desk/pulls -f title=x -f head=b -f base=main': True,
    "gh api 'repos/brahm/desk/pulls' --method POST --input x.json": True,
    'gh api --method=POST repos/brahm/desk/pulls': True,
    'gh api -X POST repos/brahm/desk/pulls/12/ccr/ready_for_review': True,
    'gh api -X POST repos/brahm/desk/pulls/12/ready_for_review': True,
    'gh -R brahm/desk api repos/brahm/desk/pulls -f title=x': True,
    "gh api -f body='x; y' repos/brahm/desk/pulls -f title=t": True,
    'cd /x && gh api repos/brahm/desk/pulls -F title=x > out.json': True,
    'gh api repos/brahm/desk/pulls?state=open': False,
    'gh api repos/brahm/desk/pulls -X GET -f state=open': False,
    'gh api repos/brahm/desk/pulls/12': False,
    'gh api repos/brahm/desk/pulls/12/comments -f body=x': False,
    'gh api -X PUT repos/brahm/desk/pulls/12/merge': False,
    'echo gh api repos/brahm/desk/pulls': False,
    "gh api 'unclosed": False,
}

failed = [c for c, want in CASES.items()
          if bool(review.PR_COMMAND.search(c) or review.pr_api_call(c)) != want]
for c in failed:
    print(f'the gate is wrong on: {c} (expected {"refused" if CASES[c] else "allowed"})', file=sys.stderr)
if failed:
    sys.exit(1)
print(f'The review gate is right on {len(CASES)} commands')

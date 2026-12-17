#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Checks that the forecast of the dashboard follows the roadmap.

Usage: ci/check-forecast.py

The dashboard works out its forecast from `days_likely` of
docs/dashboard/forecast.tsv, and measures the work left in the days of
the table of phases of docs/roadmap.md. The two are written by hand.
From 9 to 17 December 2026 the roadmap grew to 176 days while the file
still said 86, and the dashboard showed a date three months early. This
script fails when `days_likely` is not the sum of the days of the table,
or when the least and the most days do not surround it.
"""
import csv
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
# A row of the table of phases: | **ID** name | delivers | rows | days |
PHASE = re.compile(r'^\| \*\*[\w.-]+\*\* .+ \| (?:\d+|-) \| (\d+) \|$')


def main():
    roadmap = (ROOT / 'docs' / 'roadmap.md').read_text(encoding='utf-8')
    total = sum(int(m.group(1)) for line in roadmap.splitlines() if (m := PHASE.match(line.strip())))
    path = ROOT / 'docs' / 'dashboard' / 'forecast.tsv'
    with open(path, encoding='utf-8', newline='') as file:
        rows = csv.DictReader((line for line in file if not line.startswith('#')), delimiter='\t')
        days = {row['key']: row['value'] for row in rows}
    low, likely, high = (int(days[f'days_{key}']) for key in ('low', 'likely', 'high'))
    if likely != total:
        sys.exit(f'docs/dashboard/forecast.tsv: days_likely is {likely}, and the phases of '
                 f'docs/roadmap.md add up to {total} days; bring the two together')
    if not low <= likely <= high:
        sys.exit(f'docs/dashboard/forecast.tsv: days_low ({low}), days_likely ({likely}) and '
                 f'days_high ({high}) are out of order')


if __name__ == '__main__':
    main()

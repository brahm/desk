#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Sums the JSON summary of cargo llvm-cov per crate and prints a Markdown
table: the lines, functions and regions that the tests run (B-064).

Usage: ci/coverage.py target/coverage.json
"""

import json
import sys
from pathlib import PurePosixPath

KINDS = ("lines", "functions", "regions")


def crate_of(filename: str) -> str | None:
    """The crate of a file under crates/, or None for any other file."""
    parts = PurePosixPath(filename).parts
    if "crates" not in parts:
        return None
    # The first part named crates: a folder of that name inside a crate is
    # one of its modules.
    at = parts.index("crates")
    return parts[at + 1] if at + 1 < len(parts) - 1 else None


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as file:
        report = json.load(file)
    crates: dict[str, dict[str, list[int]]] = {}
    for data in report.get("data", []):
        for entry in data.get("files", []):
            crate = crate_of(entry.get("filename", ""))
            if crate is None:
                continue
            sums = crates.setdefault(crate, {kind: [0, 0] for kind in KINDS})
            summary = entry.get("summary", {})
            for kind in KINDS:
                part = summary.get(kind, {})
                sums[kind][0] += int(part.get("covered", 0))
                sums[kind][1] += int(part.get("count", 0))

    def share(pair: list[int]) -> str:
        return f"{100 * pair[0] / pair[1]:.1f}%" if pair[1] else "-"

    print("| Crate | Lines | Functions | Regions | Lines run |")
    print("| --- | ---: | ---: | ---: | ---: |")
    total = {kind: [0, 0] for kind in KINDS}
    for crate in sorted(crates, key=lambda c: crates[c]["lines"][0] / max(crates[c]["lines"][1], 1)):
        sums = crates[crate]
        for kind in KINDS:
            total[kind][0] += sums[kind][0]
            total[kind][1] += sums[kind][1]
        lines = sums["lines"]
        print(
            f"| {crate} | {share(lines)} | {share(sums['functions'])} | "
            f"{share(sums['regions'])} | {lines[0]} of {lines[1]} |"
        )
    lines = total["lines"]
    print(
        f"| **All** | {share(lines)} | {share(total['functions'])} | "
        f"{share(total['regions'])} | {lines[0]} of {lines[1]} |"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())

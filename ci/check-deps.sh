#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Checks the dependency rules of the workspace that Cargo cannot express:
#
# - The format libraries are MPL-2.0 so that other programs can reuse them,
#   so they must not depend on the other Desk crates, which are
#   GPL-3.0-or-later.
# - Only desk-ui and the apps may depend on GTK, so that the converter and
#   the tests run without a display.
# - A crate depends only on the Desk crates that the picture of
#   docs/architecture.md leads it to, so that a new link between them is
#   drawn there, and decided, first (B-212).

set -euo pipefail
cd "$(dirname "$0")/.."

mpl_crates=(desk-odf desk-iwork desk-formula desk-3d desk-ooxml)
gtk_crates=(desk-ui desk-writer desk-tables desk-slides)
gtk_packages='^(gdk4|gdk4-sys|gsk4|gsk4-sys|gtk4|gtk4-sys|libadwaita|libadwaita-sys)$'

# Prints the names of the normal and build dependencies of a crate, the
# crate itself included, one per line.
dependencies() {
    cargo tree --locked --package "$1" --edges normal,build \
        --prefix none --format '{p}' | awk '{ print $1 }' | sort -u
}

status=0

for crate in "${mpl_crates[@]}"; do
    found=$(dependencies "$crate" | grep '^desk-' | grep -vx "$crate" || true)
    if [[ -n $found ]]; then
        echo "error: $crate is MPL-2.0 and must not depend on other Desk crates:" $found >&2
        status=1
    fi
done

for dir in crates/*/; do
    crate=$(basename "$dir")
    if [[ " ${gtk_crates[*]} " == *" $crate "* ]]; then
        continue
    fi
    found=$(dependencies "$crate" | grep -E "$gtk_packages" || true)
    if [[ -n $found ]]; then
        echo "error: only desk-ui and the apps may depend on GTK, but $crate depends on:" $found >&2
        status=1
    fi
done

cargo metadata --locked --no-deps --format-version 1 | python3 -c '
import json, re, sys

picture = open("docs/architecture.md", encoding="utf-8").read()
picture = picture.split("an arrow means", 1)[1].split("```")[1]
crates = dict(re.findall(r"^\s*(\w+)\[(desk-[\w-]+)", picture, re.M))
links = {crate: set() for crate in crates.values()}
for line in picture.splitlines():
    if "-->" not in line:
        continue
    steps = [[crates[n.strip()] for n in s.split("&")] for s in line.split("-->")]
    for users, used in zip(steps, steps[1:]):
        for user in users:
            links[user].update(used)


def reach(crate):
    found, left = set(), [crate]
    while left:
        for used in links[left.pop()] - found:
            found.add(used)
            left.append(used)
    return found


wrong = False
for package in json.load(sys.stdin)["packages"]:
    crate = package["name"]
    if crate not in links:
        print(f"error: {crate} is not in the picture of docs/architecture.md", file=sys.stderr)
        wrong = True
        continue
    allowed = reach(crate)
    for used in package["dependencies"]:
        name = used["name"]
        if name.startswith("desk-") and name not in allowed:
            print(f"error: {crate} depends on {name}, and the picture of "
                  "docs/architecture.md does not", file=sys.stderr)
            wrong = True
sys.exit(wrong)
' || status=1

if [[ $status -eq 0 ]]; then
    echo "Dependency rules hold for all crates."
fi
exit "$status"

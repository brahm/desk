#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# The code graph of the project, optional: a map of the code (functions,
# classes, who calls what) built by Graphify (https://github.com/Graphify-Labs/graphify,
# Apache-2.0), so that an agent asks the graph instead of reading files one
# by one. It is built from the code alone, with no model and no tokens, in
# the folder graphify-out/, which git ignores: every session builds its own
# in seconds, on the machine where the agent runs (a cloud thread included),
# and the maker keeps no copy. The Second Brain (docs/brain) stays the
# memory of the project; nothing of the graph is copied into a note.
#
# Usage: scripts/code-graph.sh [update]        build or refresh the graph
#        scripts/code-graph.sh explain NAME    a function or class and its links
#        scripts/code-graph.sh path A B        how A reaches B
#        scripts/code-graph.sh query WORDS     the part of the graph about WORDS
#
# Needs uv (https://docs.astral.sh/uv/), which runs the pinned version of
# the package graphifyy without installing it for good. Without uv it says
# so and exits 3: read the code directly. docs/kit.md, "The code graph".

set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=0.9.127   # pinned: the package is graphifyy (two y); other graphify* packages are not it
if ! command -v uvx >/dev/null; then
    echo 'code graph: uv is not installed (https://docs.astral.sh/uv/): read the code directly' >&2
    exit 3
fi
# Same graph for the same code, no model, no log of the questions in the home folder.
export PYTHONHASHSEED=0 GRAPHIFY_BACKEND=none GRAPHIFY_QUERY_LOG_DISABLE=1
graphify() { uvx --quiet --from "graphifyy==$VERSION" graphify "$@"; }

command=${1:-update}
case "$command" in
    update) graphify update . ;;
    explain|path|query)
        [ $# -ge 2 ] || { sed -n '14,17p' "$0" >&2; exit 2; }
        [ -f graphify-out/graph.json ] || graphify update . >/dev/null
        if [ "$command" = query ]; then graphify query "${*:2}"; else graphify "$@"; fi ;;
    -h|--help) sed -n '14,17p' "$0" ;;
    *) sed -n '14,17p' "$0" >&2; exit 2 ;;
esac

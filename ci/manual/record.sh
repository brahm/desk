#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Records the clips of the manual of Desk Writer (site/manual/writer) from
# the real app: builds it, then runs ci/manual/record.py in a display of
# 1280 × 720 with the language of the clips. It needs what ci/ui-test.sh
# needs, FFmpeg with libx264 and libwebp, the fonts Adwaita Sans, Inter
# and Liberation, and the locales en_US.UTF-8 and pt_BR.UTF-8.
#
#     ci/manual/record.sh            # every clip, in English and Portuguese
#     ci/manual/record.sh --lang pt format-text

set -euo pipefail
cd "$(dirname "$0")/../.."

cargo build --locked --release --quiet --package desk-writer

python=
for candidate in /usr/bin/python3 /usr/bin/python3.*[0-9]; do
    if "$candidate" -I -c 'import gi' 2>/dev/null; then
        python=$candidate
        break
    fi
done
if [[ -z $python ]]; then
    echo "No Python with PyGObject found (python3-gi)" >&2
    exit 1
fi

run() {
    local lang=$1
    shift
    local locale=en_US.UTF-8 language=en
    if [[ $lang == pt ]]; then
        locale=pt_BR.UTF-8 language=pt_BR
    fi
    # A home of its own, so that the header bar shows ~/Documents.
    HOME=$(mktemp -d) LANG=$locale LC_ALL=$locale LANGUAGE=$language \
        ci/manual/session.sh "$python" -I ci/manual/record.py --lang "$lang" "$@"
}

if [[ ${1:-} == --lang ]]; then
    run "$2" "${@:3}"
else
    run en "$@"
    run pt "$@"
fi

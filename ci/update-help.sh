#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# The guide of Desk Writer, in Mallard in help/C (INT-23), and its
# translations, one catalog per language of po/LINGUAS in help/<lang>.
#
#   ci/update-help.sh            extracts the strings of the pages into
#                                help/desk-help.pot and merges them into
#                                the catalogs;
#   ci/update-help.sh --check    validates the pages and fails when the
#                                template is out of date or a catalog
#                                does not build;
#   ci/update-help.sh --install DIR
#                                writes the pages, in English and in each
#                                language, to DIR/<lang>/<app id>, where
#                                Yelp finds help:<app id>.
#
# It needs itstool, yelp-tools and the gettext tools, which
# ci/setup-env.sh installs.

set -euo pipefail
cd "$(dirname "$0")/.."

app=br.com.brahm.Desk.Writer
pages=(help/C/*.page)

languages() {
    grep -v -e '^#' -e '^$' po/LINGUAS
}

case ${1:-} in
--check)
    yelp-check validate help/C
    fresh=$(mktemp)
    trap 'rm -f "$fresh"' EXIT
    itstool -o "$fresh" "${pages[@]}" help/C/legal.xml
    if ! diff <(msgcat --no-location --sort-output "$fresh" | grep -v POT-Creation-Date) \
        <(msgcat --no-location --sort-output help/desk-help.pot | grep -v POT-Creation-Date) >/dev/null; then
        echo "help/desk-help.pot is out of date; run ci/update-help.sh" >&2
        exit 1
    fi
    for language in $(languages); do
        msgfmt --check --output-file=/dev/null "help/$language/$language.po"
        echo "help $language: $(msgfmt --statistics --output-file=/dev/null "help/$language/$language.po" 2>&1)"
    done
    ;;
--install)
    dest=${2:?the directory to install the help in}
    install -d "$dest/C/$app"
    install -m644 help/C/*.page help/C/legal.xml "$dest/C/$app"
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    for language in $(languages); do
        [[ -f help/$language/$language.po ]] || continue
        msgfmt --output-file="$work/$language.mo" "help/$language/$language.po"
        install -d "$dest/$language/$app"
        # legal.xml is included by every page, so it is translated too.
        itstool -m "$work/$language.mo" -o "$dest/$language/$app" "${pages[@]}" help/C/legal.xml
    done
    ;;
*)
    itstool -o help/desk-help.pot "${pages[@]}" help/C/legal.xml
    for language in $(languages); do
        mkdir -p "help/$language"
        if [[ -f help/$language/$language.po ]]; then
            msgmerge --quiet --update --backup=none "help/$language/$language.po" help/desk-help.pot
        else
            msginit --no-translator --locale="$language.UTF-8" --input=help/desk-help.pot \
                --output-file="help/$language/$language.po"
        fi
    done
    ;;
esac

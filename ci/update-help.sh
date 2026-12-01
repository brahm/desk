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
    itstool -o "$fresh" "${pages[@]}" help/C/legal.xml
    if ! diff <(msgcat --no-location --sort-output "$fresh" | grep -v POT-Creation-Date) \
        <(msgcat --no-location --sort-output help/desk-help.pot | grep -v POT-Creation-Date) >/dev/null; then
        echo "help/desk-help.pot is out of date; run ci/update-help.sh" >&2
        exit 1
    fi
    built=$(mktemp -d)
    trap 'rm -rf "$fresh" "$built"' EXIT
    for language in $(languages); do
        catalog=help/$language/$language.po
        if [[ ! -f $catalog ]]; then
            echo "$catalog is missing; run ci/update-help.sh" >&2
            exit 1
        fi
        # The catalog holds every string of the template as it is now.
        if ! msgcmp --use-fuzzy --use-untranslated "$catalog" help/desk-help.pot 2>/dev/null; then
            echo "$catalog is not merged with help/desk-help.pot; run ci/update-help.sh" >&2
            exit 1
        fi
        msgfmt --check --output-file="$built/$language.mo" "$catalog"
        echo "help $language: $(msgfmt --statistics --output-file=/dev/null "$catalog" 2>&1)"
        # The translated pages are valid Mallard too.
        mkdir -p "$built/$language"
        # itstool keeps the English of a translation whose markup does not
        # match, with a warning, which fails the check.
        itstool -m "$built/$language.mo" -o "$built/$language" "${pages[@]}" help/C/legal.xml \
            2>"$built/$language.log"
        # Only the warnings of itstool itself count: the itstool of some
        # systems also prints warnings of Python about its own code.
        if grep -q -e '^Warning: ' -e '^Error: ' "$built/$language.log"; then
            grep -A1 -e '^Warning: ' -e '^Error: ' "$built/$language.log" >&2
            exit 1
        fi
        yelp-check validate "$built/$language"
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

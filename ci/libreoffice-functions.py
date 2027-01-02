#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Writes the names and the help of the functions in the languages of
po/LINGUAS, from the translations of LibreOffice (po/functions, MPL 2.0).

    ci/libreoffice-functions.py SOURCE RESOURCES

SOURCE is a folder with these files of the source of LibreOffice:
formula/inc/core_resource.hrc, sc/inc/scfuncs.hrc, scaddins/inc/analysis.hrc
and scaddins/inc/strings.hrc. RESOURCES is a folder with the unpacked language
packs of the same version, where each language has a folder named as LibreOffice
names it, with LC_MESSAGES/for.mo, sc.mo and sca.mo somewhere under it.

Each line of a file is a function that LibreOffice has: its name in Desk, its
name in the language, what it gives, and then the name and the meaning of each
argument, in the order in which Desk writes them. A cell is empty where the
translation is missing, and Desk shows its own English text there.
"""

import gettext
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "po" / "functions"
FUNCTIONS = ROOT / "crates" / "desk-formula" / "src"

# Functions with another name in LibreOffice.
OTHER_NAME = {
    "BASETONUM": "DECIMAL",
    "BONDDURATION": "DURATION",
    "BONDMDURATION": "MDURATION",
    "FORMULATEXT": "FORMULA",
    "NUMTOBASE": "BASE",
}
# Functions of iWork that do something else than the ones of LibreOffice of the
# same name.
ANOTHER = {"DURATION", "REGEX"}
# DURATION is the length of a time in Desk, so the function of a bond keeps its
# English name.
ENGLISH_NAME = {"BONDDURATION"}
# The folders of LibreOffice that are named otherwise.
FOLDERS = {"pa": "pa_IN"}
# The English of Desk is that of its own help.
WITHOUT = {"en_GB"}
# LibreOffice has English names in some languages, with one or two left in the
# language: with fewer than this the names stay in English.
FEWEST_NAMES = 20
# Serbian in Latin letters is written from the one in Cyrillic letters, which
# is the one that LibreOffice translates.
LATIN = dict(
    zip(
        "абвгдђежзијклљмнњопрстћуфхцчџш",
        "a b v g d đ e ž z i j k l lj m n nj o p r s t ć u f h c č dž š".split(),
        strict=True,
    )
)


def desk_functions():
    """The functions of Desk with the names of their arguments."""
    pattern = re.compile(r'"([A-Z][A-Z0-9.]*)",\s*(?:"\w+",\s*)?"\1\(([^"]*)\)",\s*"')
    found = {}
    for path in [FUNCTIONS / "functions.rs", *sorted((FUNCTIONS / "functions").glob("*.rs"))]:
        for name, inside in pattern.findall(path.read_text(encoding="utf-8")):
            arguments = []
            for part in re.split(r"[,()]", inside):
                argument = part.strip(" []")
                if argument[:1].islower() and argument not in arguments:
                    arguments.append(argument)
            found[name] = arguments
    return dict(sorted(found.items()))


def libreoffice_functions(source):
    """The functions of LibreOffice: the catalog of each one, the context and
    the text of its name, and those of its help."""
    text = r'NC_\("(\w+)", "((?:[^"\\]|\\.)*)"\)'

    def read(name):
        return next(source.rglob(name)).read_text(encoding="utf-8")

    def arrays(content):
        found = re.findall(r"const TranslateId (\w+)\[\] =\s*\{(.*?)\};", content, re.S)
        return {name: re.findall(text, body) for name, body in found}

    functions = {}
    help_of = arrays(read("analysis.hrc"))
    for context, name in re.findall(text, read("strings.hrc")):
        if context.startswith("ANALYSIS_FUNCNAME_"):
            texts = help_of[context.replace("FUNCNAME_", "")]
            functions[name] = ("sca", "sca", (context, name), texts)
    names = read("core_resource.hrc").split("RID_STRLIST_FUNCTION_NAMES[] =")[1]
    help_of = arrays(read("scfuncs.hrc"))
    for context, name, code in re.findall(text + r"\s*,\s*(\w+)", names):
        if code + "_ARY" in help_of:
            functions[name] = ("for", "sc", (context, name), help_of[code + "_ARY"])
    return functions


def clean(text):
    """A text in one cell, on one line."""
    return " ".join(text.split())


def in_latin(text):
    """A text in Serbian in Latin letters."""
    letters = LATIN | {c.upper(): latin.capitalize() for c, latin in LATIN.items()}
    return text.translate(str.maketrans(letters))


def lines(language, desk, libreoffice, resources):
    folder = FOLDERS.get(language, language)
    catalogs = {}
    for path in resources.rglob(f"{folder}/LC_MESSAGES/*.mo"):
        with open(path, "rb") as file:
            catalogs[path.stem] = gettext.GNUTranslations(file)

    def translated(catalog, message):
        context, text = message
        found = catalogs[catalog].pgettext(context, text)
        return "" if found == text else clean(found)

    rows = []
    for name, arguments in desk.items():
        entry = libreoffice.get(OTHER_NAME.get(name, name))
        if entry is None or name in ANOTHER:
            continue
        names, helps, own, texts = entry
        local = "" if name in ENGLISH_NAME else translated(names, own).upper()
        row = [name, local, translated(helps, texts[0])]
        for place in range(len(arguments)):
            pair = texts[1 + 2 * place : 3 + 2 * place]
            row += [translated(helps, message) for message in pair] or ["", ""]
        rows.append(row)
    # A name that two functions share, or that a formula cannot have, says
    # nothing.
    shared = [row[1] for row in rows if row[1]]
    english = set(desk)
    for row in rows:
        if shared.count(row[1]) > 1 or row[1] in english - {row[0]} or not re.fullmatch(r"[^\W\d][\w.]*", row[1]):
            row[1] = ""
    if sum(bool(row[1]) for row in rows) < FEWEST_NAMES:
        for row in rows:
            row[1] = ""
    return ["\t".join(row).rstrip("\t") for row in rows if any(row[1:])]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, resources = map(Path, sys.argv[1:])
    desk = desk_functions()
    libreoffice = libreoffice_functions(source)
    OUT.mkdir(exist_ok=True)
    for language in (ROOT / "po" / "LINGUAS").read_text(encoding="utf-8").split("\n"):
        if not language or language.startswith("#") or language in WITHOUT:
            continue
        rows = lines(language.removesuffix("@latin"), desk, libreoffice, resources)
        if language.endswith("@latin"):
            rows = [in_latin(row) for row in rows]
        (OUT / f"{language}.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
        named = sum(row.split("\t")[1] != "" for row in rows)
        print(f"{language}: {len(rows)} functions, {named} names")


if __name__ == "__main__":
    main()

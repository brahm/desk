#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""What a document keeps besides its content, in the three apps (SF-17):
its password, its lock, its information and its language.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus.
"""

import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from files import activate, is_on  # noqa: E402
from slides import FOREIGN_ODP  # noqa: E402
from tables import FOREIGN_ODS, app_named, check, press, showing_named, type_text, wait_for, walk  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
PLAIN = ROOT / "corpus" / "fixtures" / "odf" / "plain.odt"

# Each app: its name, the files of a document of another program, or the
# document, the extension, an action that changes it, and the rows of the
# inventory: password, lock and information.
APPS = [
    ("Tables", FOREIGN_ODS, "ods", "add-sheet", ("T028", "T029", "T030")),
    ("Slides", FOREIGN_ODP, "odp", "new-slide", ("S028", "S029", "S030")),
    ("Writer", PLAIN, "odt", "insert-table", ("W026", "W027", "W028")),
]


def takes_a_password(name, path, row):
    """Set Password encrypts the file, the app goes on with it, and the
    file opens again only with the password."""
    binary = f"desk-{name.lower()}"

    def encrypted():
        try:
            with zipfile.ZipFile(path) as package:
                return "encryption-data" in package.read("META-INF/manifest.xml").decode()
        except (zipfile.BadZipFile, KeyError, OSError):
            return False

    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)])
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its document", lambda: is_on(name, "set-password"))
        activate(name, "set-password")
        # What is typed before the field has the keyboard is lost.
        wait_for("the field of the password", lambda: any(
            n.get_name() == "Password" and n.get_state_set().contains(Atspi.StateType.FOCUSED) for n in walk(app)))
        type_text("azul")
        press("alt+v")
        type_text("azul")
        press("Return")
        wait_for("the encrypted file", encrypted)
        check(f"a document of Desk {name} takes a password, and its file is encrypted ({row})", process.poll() is None)
    finally:
        process.kill()
        process.wait()
    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)])
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("the question of the password", lambda: showing_named(app, "Password Required"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary, "windowfocus", "--sync"],
            check=True, capture_output=True,
        )
        check(f"and Desk {name} asks for it before the file opens", not is_on(name, "properties"))
        type_text("azul")
        press("Return")
        wait_for("the document opened with its password", lambda: is_on(name, "change-password"))
        check(f"and opens it with the password ({row}, SF-17 AC-1)", True)
    finally:
        process.terminate()
        process.wait(timeout=10)


def language(app, holds):
    """Language and Region of a presentation, with the dialog that
    tests/ui/writer.py goes through (S033, SF-17 AC-4)."""
    check("a presentation follows the language of the system at first", not holds("styles.xml", "fo:language="))
    activate("Slides", "language-region")
    wait_for("the dialog of the language", lambda: showing_named(app, "Apply"))
    # Opens the list of languages, and chooses the one after System.
    press("alt+l")
    time.sleep(0.5)
    press("Down", "Return")
    time.sleep(0.5)
    apply = next(n for n in walk(app) if n.get_name() == "Apply" and n.get_n_actions() > 0)
    apply.do_action(0)
    wait_for("the language in the file", lambda: holds("styles.xml", "fo:language="))
    check("Language and Region of Desk Slides is kept in the file (S033, SF-17 AC-4)", True)
    wait_for("the dialog to close", lambda: showing_named(app, "Apply") is None)


def keeps(name, path, edit, rows):
    """Document Info changes what a document says of itself, and Lock
    Document keeps it from edits until Unlock, both kept in the file
    (SF-17 AC-2, AC-3)."""
    binary = f"desk-{name.lower()}"

    def content(part="content.xml"):
        """What the file has, or None while it is being written."""
        try:
            with zipfile.ZipFile(path) as package:
                return package.read(part).decode()
        except (zipfile.BadZipFile, KeyError, OSError):
            return None

    def holds(part, text):
        return text in (content(part) or "")

    def start():
        process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)])
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its document", lambda: is_on(name, "properties"))
        return process, app

    process, app = start()
    try:
        activate(name, "properties")
        for field, text in (("Title", "Trip of May"), ("Keywords, Separated by Commas", "sea, sun")):
            row = wait_for(f"the field {field}", lambda: next(
                (n for n in walk(app) if n.get_name() == field and n.get_role() == Atspi.Role.TEXT), None))
            Atspi.EditableText.set_text_contents(row, text)
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary, "windowfocus", "--sync"],
            check=True, capture_output=True,
        )
        press("Escape")
        wait_for("the information in the file", lambda: holds("meta.xml", "<dc:title>Trip of May</dc:title>"))
        check(
            f"Document Info of Desk {name} keeps the title and the keywords in the file ({rows[0]}, SF-17 AC-3)",
            holds("meta.xml", "<meta:keyword>sea</meta:keyword>") and holds("meta.xml", "<meta:keyword>sun</meta:keyword>"),
        )
        activate(name, "undo")
        wait_for("the information taken back", lambda: content("meta.xml") and not holds("meta.xml", "Trip of May"))
        check(f"and Undo takes it back in Desk {name}", True)

        activate(name, "lock-document")
        # The banner is in the tree while it is hidden: its button is not.
        wait_for("the banner of the lock", lambda: showing_named(app, "Unlock"))
        wait_for("the lock in the file", lambda: holds("settings.xml", "LoadReadonly"))
        on = [action for action in ("undo", "reduce-file-size") if is_on(name, action)]
        check(f"Undo is off in a locked document of Desk {name} ({rows[1]}): {on or 'off'}", not on)
        # Off in Desk Tables; in the others it rings the bell.
        locked = content()
        activate(name, edit)
        # Longer than the automatic save waits.
        time.sleep(3)
        check(f"a locked document of Desk {name} takes no change ({rows[1]}, SF-17 AC-2)", locked and content() == locked)
        process.terminate()
        process.wait(timeout=10)
        process, app = start()
        wait_for("the lock of a document opened again", lambda: showing_named(app, "Unlock"))
        check(f"a locked document of Desk {name} opens locked, with its banner ({rows[1]})", True)
        unlock = next(n for n in walk(app) if n.get_name() == "Unlock" and n.get_n_actions() > 0)
        unlock.do_action(0)
        wait_for("the document unlocked", lambda: is_on(name, edit) and showing_named(app, "Unlock") is None)
        activate(name, edit)
        wait_for("the change in the file", lambda: content() not in (None, locked))
        check(f"Unlock lets the document of Desk {name} change again ({rows[1]})", True)
        if name == "Slides":
            language(app, holds)
    finally:
        process.terminate()
        process.wait(timeout=10)


def write(path, files):
    with zipfile.ZipFile(path, "w") as package:
        for part, data in files.items():
            package.writestr(part, data)


def foreign(files, extension):
    """The files of a document of another program with a picture that is
    not in it, in its first sheet or slide."""
    frame = (
        '<draw:frame xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" '
        'xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" '
        'xmlns:xlink="http://www.w3.org/1999/xlink" svg:width="2cm" svg:height="2cm">'
        '<draw:image xlink:href="Pictures/boat.png"/></draw:frame>'
    )
    content = files["content.xml"]
    if extension == "ods":
        content = re.sub(r"(<table:table [^>]*>)", rf"\1<table:shapes>{frame}</table:shapes>", content, count=1)
    else:
        content = re.sub(r"<draw:page ([^>]*)/>", rf"<draw:page \1>{frame}</draw:page>", content, count=1)
    return {**files, "content.xml": content}


def warns(name, path, edit, row):
    """A file of another program that Desk does not read whole opens with
    the banner of Document Warnings, which lists what it lost, and is not
    saved over without asking (SF-17 AC-6, D-031)."""
    binary = f"desk-{name.lower()}"
    before = path.read_bytes()
    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)])
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("the banner of the warnings", lambda: showing_named(app, "See Warnings"))
        activate(name, "warnings")
        wait_for("the picture in the list", lambda: any(
            "“Pictures/boat.png”, which is not in the file" in (n.get_name() or "") for n in walk(app)))
        check(f"Document Warnings of Desk {name} names what the file lost ({row}, SF-17 AC-6, AC-7)", True)
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary, "windowfocus", "--sync"],
            check=True, capture_output=True,
        )
        press("Escape")
        wait_for("the list to close", lambda: showing_named(app, "Clear All") is None)
        activate(name, edit)
        # Longer than the automatic save waits.
        time.sleep(3)
        check(f"Desk {name} does not save by itself over a file it did not read whole", path.read_bytes() == before)
        press("ctrl+s")
        wait_for("the question", lambda: showing_named(app, "Save Over"))
        check(f"and Save asks before it does (D-031, {row})", path.read_bytes() == before)
    finally:
        process.kill()
        process.wait()


def with_font(files, extension):
    """The files of a document of another program whose text asks for a
    font that nobody has."""
    family = "table-cell" if extension == "ods" else "text"
    content = files["content.xml"].replace(
        "<office:body>",
        '<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" '
        'xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">'
        f'<style:style style:name="T1" style:family="{family}">'
        '<style:text-properties fo:font-family="Nowhere Sans"/></style:style></office:automatic-styles><office:body>',
    )
    if extension == "ods":
        content = content.replace("<table:table-cell ", '<table:table-cell table:style-name="T1" ', 1)
    else:
        content = re.sub(
            r"<draw:page ([^>]*)/>",
            r'<draw:page \1><draw:frame xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" '
            r'svg:width="9cm" svg:height="3cm"><draw:text-box><text:p><text:span text:style-name="T1">'
            r"Hello</text:span></text:p></draw:text-box></draw:frame></draw:page>",
            content, count=1,
        )
    return {**files, "content.xml": content}


def replaces_a_font(name, path, row):
    """Document Warnings lists a font that the system lacks, and Replace
    puts another in its place in the document (SF-17 AC-6)."""
    binary = f"desk-{name.lower()}"

    def content():
        try:
            with zipfile.ZipFile(path) as package:
                return package.read("content.xml").decode() + package.read("styles.xml").decode()
        except (zipfile.BadZipFile, KeyError, OSError):
            return "Nowhere Sans"

    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)])
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("the banner of the warnings", lambda: showing_named(app, "See Warnings"))
        activate(name, "warnings")
        missing = "The font Nowhere Sans is not installed"
        listed = lambda: next((n for n in walk(app) if (n.get_name() or "").startswith(missing)), None)  # noqa: E731
        line = wait_for("the font in the list", listed)
        while line.get_role() != Atspi.Role.LIST_ITEM:
            line = line.get_parent()
        next(n for n in walk(line) if n.get_name() == "Replace…" and n.get_n_actions() > 0).do_action(0)
        wait_for("the list of fonts", lambda: showing_named(app, "Select"))
        time.sleep(1)
        type_text("Liberation Serif")
        time.sleep(1)
        # From the search to the list, and to its one row.
        press("Down", "space")

        def select():
            return next((n for n in walk(app) if n.get_name() == "Select" and n.get_n_actions() > 0
                         and n.get_state_set().contains(Atspi.StateType.SENSITIVE)), None)

        wait_for("a font chosen", select).do_action(0)
        wait_for("the font to leave the list", lambda: listed() is None)
        wait_for("the other font in the file", lambda: "Nowhere Sans" not in content() and "Liberation Serif" in content())
        check(f"Replace of Desk {name} puts another font in place of one the system lacks ({row}, SF-17 AC-6)", True)
    finally:
        process.kill()
        process.wait()


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-keeps-"))
    try:
        for name, files, extension, edit, (password, lock, information) in APPS:
            path = work / f"Trip.{extension}"
            if not isinstance(files, Path):
                row = "T013" if name == "Tables" else "S010"
                write(path, foreign(files, extension))
                warns(name, path, edit, row)
                write(path, with_font(files, extension))
                replaces_a_font(name, path, row)
            if isinstance(files, Path):
                shutil.copy(files, path)
            else:
                write(path, files)
            keeps(name, path, edit, (information, lock))
            takes_a_password(name, path, password)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

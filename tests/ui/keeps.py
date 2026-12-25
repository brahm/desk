#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""What a document keeps besides its content, in the three apps (SF-17):
its password, its lock, its information and its language.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus.
"""

import os
import random
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zipfile
import zlib
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from files import activate, is_on, pick  # noqa: E402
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


def language(name, app, holds, row):
    """Language and Region of a text document or a presentation (SF-17
    AC-4)."""
    check(f"a document of Desk {name} follows the language of the system at first", not holds("styles.xml", "fo:language="))
    activate(name, "language-region")
    wait_for("the dialog of the language", lambda: showing_named(app, "Done"))
    # Opens the list of languages, searches it, and chooses the one found.
    press("alt+l")
    time.sleep(0.5)
    type_text("japan")
    time.sleep(0.5)
    press("Down", "Return")
    time.sleep(0.5)
    done = next(n for n in walk(app) if n.get_name() == "Done" and n.get_n_actions() > 0)
    done.do_action(0)
    wait_for("the language in the file", lambda: holds("styles.xml", "fo:language="))
    check(f"Language and Region of Desk {name} is kept in the file ({row}, SF-17 AC-4)", True)
    wait_for("the dialog to close", lambda: showing_named(app, "Done") is None)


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
        if name != "Tables":
            language(name, app, holds, {"Slides": "S033", "Writer": "W072"}[name])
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
    elif extension == "odt":
        content = content.replace("<text:p/>", f"<text:p>{frame}</text:p>")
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


def noise(side):
    """A PNG of `side` pixels a side that does not pack: about 3 bytes a
    pixel."""
    rows = b"".join(b"\0" + random.Random(row).randbytes(side * 3) for row in range(side))
    out = b"\x89PNG\r\n\x1a\n"
    for kind, data in ((b"IHDR", struct.pack(">IIBBBBB", side, side, 8, 2, 0, 0, 0)), (b"IDAT", zlib.compress(rows)), (b"IEND", b"")):
        out += struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return out


def reduces(work, name, extension, files, row):
    """Reduce File Size tells how large the file is and would be, makes
    its pictures smaller in this document as one change, or in a copy
    (SF-17 AC-5)."""
    binary = f"desk-{name.lower()}"
    path = work / f"Boats.{extension}"
    manifest = files["META-INF/manifest.xml"].replace(
        "</manifest:manifest>",
        '<manifest:file-entry manifest:full-path="Pictures/boat.png" manifest:media-type="image/png"/></manifest:manifest>',
    )
    write(path, {**foreign(files, extension), "META-INF/manifest.xml": manifest, "Pictures/boat.png": noise(900)})
    large = path.stat().st_size

    def pictures(file):
        """How large the pictures of a file are, or none while it is
        written."""
        try:
            with zipfile.ZipFile(file) as package:
                return sum(i.file_size for i in package.infolist() if i.filename.endswith(".png") and "humbnail" not in i.filename)
        except (zipfile.BadZipFile, OSError):
            return 0

    def button(label):
        return next((n for n in walk(app) if n.get_name() == label and n.get_n_actions() > 0
                     and n.get_state_set().contains(Atspi.StateType.SHOWING)), None)

    # The file dialog of GTK, which is on the accessibility bus with the app.
    env = dict(os.environ, GDK_DEBUG="no-portals")
    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)], env=env)
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its document", lambda: is_on(name, "reduce-file-size"))
        activate(name, "reduce-file-size")
        wait_for("the dialog", lambda: button("Reduce a Copy"))

        def sizes():
            """The two sizes, in MB or KB, once they are known."""
            shown = [n.get_name() or "" for n in walk(app)]
            found = [re.fullmatch(r"([\d.]+)\s([kM])B", text) for text in shown]
            found = [float(m[1]) * (1000 if m[2] == "M" else 1) for m in found if m]
            return found if len(found) >= 2 else None

        now, then = wait_for("the sizes", sizes)[:2]
        check(
            f"Reduce File Size of Desk {name} tells the size of the file and an estimate: {now} and {then} KB ({row})",
            abs(now * 1000 - large) < large / 10 and then < now / 4,
        )
        button("Reduce This File").do_action(0)
        wait_for("the smaller picture in the file", lambda: 0 < pictures(path) < large / 4)
        small = path.stat().st_size
        check(
            f"Reduce This File makes the file of Desk {name} smaller, about as estimated ({row}, SF-17 AC-5)",
            abs(small - then * 1000) < large / 10,
        )
        wait_for("the dialog to close", lambda: showing_named(app, "Reducing File Size…") is None)
        if name == "Tables":
            activate(name, "reduce-file-size")
            wait_for("the dialog", lambda: button("Reduce a Copy")).do_action(0)
            same = work / f"Same.{extension}"
            pick(app, "Reduce File Size", "Save", same)
            wait_for("the notice", lambda: showing_named(app, "Nothing could be made smaller"))
            check(f"Reduce a Copy makes no file when nothing gets smaller ({row})", not same.exists())
        activate(name, "undo")
        wait_for("the large picture back in the file", lambda: pictures(path) > large / 2)
        check(f"and Undo of Desk {name} brings the picture back as it was", True)

        activate(name, "reduce-file-size")
        wait_for("the dialog", lambda: button("Reduce a Copy")).do_action(0)
        copy = work / f"Boats copy.{extension}"
        folder = work / "Small"
        folder.mkdir(exist_ok=True)
        pick(app, "Reduce File Size", "Save", folder / copy.name)
        copy = folder / copy.name
        wait_for("the copy", lambda: 0 < pictures(copy) < large / 4)
        # Longer than the automatic save waits.
        time.sleep(3)
        check(f"Reduce a Copy of Desk {name} leaves the document as it is ({row})", pictures(path) > large / 2)
    finally:
        process.terminate()
        process.wait(timeout=10)


# A text document of another program, for the picture that `foreign` puts
# in it.
FOREIGN_ODT = {
    "mimetype": "application/vnd.oasis.opendocument.text",
    "META-INF/manifest.xml": FOREIGN_ODP["META-INF/manifest.xml"].replace(".presentation", ".text"),
    "content.xml": (
        '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3">'
        "<office:body><office:text><text:p/></office:text></office:body></office:document-content>"
    ),
}


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-keeps-"))
    try:
        for name, files, extension, edit, (password, lock, information) in APPS:
            path = work / f"Trip.{extension}"
            if isinstance(files, Path):
                write(path, foreign(FOREIGN_ODT, extension))
                warns(name, path, edit, "W009")
            else:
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
            row = {"Tables": "T031", "Slides": "S031", "Writer": "W029"}[name]
            reduces(work, name, extension, FOREIGN_ODT if isinstance(files, Path) else files, row)
            takes_a_password(name, path, password)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

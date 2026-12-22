#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Export To: one dialog with a tab for each format that the app writes,
and the file it makes (SF-15).

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
import zlib
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from files import activate, is_on, pick  # noqa: E402
from sidebar import click  # noqa: E402
from slides import FOREIGN_ODP  # noqa: E402
from tables import app_named, check, press, showing_named, wait_for, walk  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
PLAIN = ROOT / "corpus" / "fixtures" / "odf" / "plain.odt"


def control(app, label):
    """What shows with the name `label` and can be pressed."""
    return next(
        (
            n
            for n in walk(app)
            if n.get_name() == label and n.get_n_actions() > 0 and n.get_state_set().contains(Atspi.StateType.SHOWING)
        ),
        None,
    )


def press_control(app, label):
    wait_for(label, lambda: control(app, label)).do_action(0)


def part(path, name):
    """A part of a package, or nothing while it is being written."""
    try:
        with zipfile.ZipFile(path) as package:
            return package.read(name).decode()
    except (zipfile.BadZipFile, KeyError, OSError):
        return ""


def unpacked(pdf):
    """The bytes of a PDF with its compressed streams open."""
    data = pdf.read_bytes()
    for stream in re.finditer(rb"stream\r?\n", data):
        try:
            data += zlib.decompressobj().decompress(data[stream.end():])
        except zlib.error:
            pass
    return data


def opened(name, path):
    binary = f"desk-{name.lower()}"
    # The file dialog of GTK, which is on the accessibility bus with the app.
    env = dict(os.environ, GDK_DEBUG="no-portals")
    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)], env=env)
    app = wait_for(f"Desk {name}", lambda: app_named(binary))
    wait_for("its document", lambda: is_on(name, "export-pdf"))
    return process, app


def text_document(work):
    path = work / "Trip.odt"
    shutil.copy(PLAIN, path)
    process, app = opened("Writer", path)
    try:
        activate("Writer", "export-word")
        wait_for("the dialog", lambda: control(app, "Save…"))
        check("Export To of Desk Writer has a tab for each format (W031, SF-15 AC-1)",
              all(showing_named(app, tab) for tab in ("PDF", "Word", "EPUB")))
        check("and opens in that of the command", showing_named(app, "Image Quality") is None
              and showing_named(app, "Require Password to Open") is not None)
        press_control(app, "Save…")
        wait_for("the file dialog", lambda: showing_named(app, "Export to Word"))
        subprocess.run(["xdotool", "search", "--sync", "--name", "Export to Word", "windowfocus", "--sync"], check=True)
        press("Escape")
        wait_for("the file dialog to close", lambda: showing_named(app, "Export to Word") is None)
        check("Cancel in the file dialog comes back to the Export dialog (SF-15 AC-2)",
              control(app, "Save…") is not None)
        press_control(app, "Save…")
        word = work / "Out" / "Trip.docx"
        word.parent.mkdir()
        pick(app, "Export to Word", "Save", word)
        wait_for("the Word document", lambda: "<w:document" in part(word, "word/document.xml"))
        wait_for("the dialog to close", lambda: control(app, "Save…") is None)
        check("Export To writes a Word document (W172)", True)

        activate("Writer", "export-pdf")
        wait_for("the PDF tab", lambda: showing_named(app, "Image Quality"))
        press_control(app, "EPUB")
        wait_for("the EPUB tab", lambda: showing_named(app, "Layout"))
        press_control(app, "Save…")
        book = work / "Out" / "Trip.epub"
        pick(app, "Export to EPUB", "Save", book)
        wait_for("the book", lambda: "<dc:title>Trip</dc:title>" in part(book, "OEBPS/content.opf"))
        wait_for("the dialog to close", lambda: control(app, "Save…") is None)
        check("the format can be changed in the dialog, which writes a book (W174, SF-15 AC-1)", True)

        activate("Writer", "export-pdf")
        press_control(app, "Cancel")
        wait_for("the dialog to close", lambda: control(app, "Save…") is None)
        check("Cancel makes no file", not list((work / "Out").glob("*.pdf")))

        activate("Writer", "export-pdf")
        press_control(app, "Save…")
        pdf = work / "Out" / "Text.pdf"
        pick(app, "Export to PDF", "Save", pdf)
        wait_for("the PDF", lambda: pdf.exists() and pdf.read_bytes().rstrip().endswith(b"%%EOF"))
        check("Export To writes a PDF tagged for screen readers (W173, PS-1966)",
              b"/StructTreeRoot" in unpacked(pdf))
    finally:
        process.terminate()
        process.wait(timeout=10)


def prints_a_selection(app):
    """The print dialog offers the slides selected in the sidebar, where
    the slide shown always is one of them, and has the tab of the
    document."""

    def in_print(role, label):
        return next((n for n in walk(app) if n.get_name() == label and n.get_role() == role), None)

    def selection_is_on():
        choice = wait_for("the print dialog", lambda: in_print(Atspi.Role.RADIO_BUTTON, "Selection"))
        return choice.get_state_set().contains(Atspi.StateType.SENSITIVE)

    activate("Slides", "sidebar")
    wait_for("the sidebar to hide", lambda: showing_named(app, "Slide 1") is None)
    activate("Slides", "print")
    check("Print offers no selection while the sidebar shows none (SF-15 AC-7)", not selection_is_on())
    check("Print has the tab of the document (EXP-04, W034)", in_print(Atspi.Role.PAGE_TAB, "Document") is not None)
    subprocess.run(["xdotool", "search", "--sync", "--onlyvisible", "--name", "^Print$", "windowfocus", "--sync"], check=True)
    press("Escape")
    wait_for("the print dialog to close", lambda: in_print(Atspi.Role.RADIO_BUTTON, "Selection") is None)
    activate("Slides", "sidebar")
    window = subprocess.run(
        ["xdotool", "search", "--sync", "--onlyvisible", "--class", "desk-slides"],
        check=True, capture_output=True, text=True,
    ).stdout.split()[-1]
    click(window, wait_for("the second slide", lambda: showing_named(app, "Slide 2")), 1)
    activate("Slides", "print")
    check("and the slides selected in the sidebar (W034, SF-15 AC-7)", selection_is_on())


def presentation(work):
    path = work / "Trip.odp"
    with zipfile.ZipFile(path, "w") as package:
        for name, data in FOREIGN_ODP.items():
            package.writestr(name, data)
    process, app = opened("Slides", path)
    try:
        activate("Slides", "export-pdf")
        wait_for("the dialog", lambda: control(app, "Save…"))
        check("Export To of Desk Slides has no tab while PDF is its one format (SF-15 AC-1)",
              showing_named(app, "Image Quality") is not None and showing_named(app, "Word") is None)
        press_control(app, "Save…")
        pdf = work / "Out" / "Trip.pdf"
        pick(app, "Export to PDF", "Save", pdf)
        wait_for("the PDF", lambda: pdf.exists() and pdf.read_bytes().startswith(b"%PDF"))
        check("and writes a PDF (W173)", True)
        wait_for("the dialog to close", lambda: control(app, "Save…") is None)
        prints_a_selection(app)
    finally:
        process.terminate()
        process.wait(timeout=10)


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-exports-"))
    try:
        text_document(work)
        presentation(work)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

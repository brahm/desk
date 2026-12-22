#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""The life of a file in the three apps, which the shared window gives
them (SF-13, SF-14): the recent files, the versions, Rename, My Templates
and what new documents start from.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus.
"""

import os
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
from helpers.chooser import press_card, start_blank  # noqa: E402
from slides import FOREIGN_ODP  # noqa: E402
from tables import FOREIGN_ODS, app_named, check, press, showing_named, type_text, wait_for, walk  # noqa: E402
from writer import CONVERT, FIXTURE, pick, text_of  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
DATA = Path(os.environ["XDG_DATA_HOME"])
PREFERENCES = Path(os.environ["XDG_CONFIG_HOME"]) / "desk" / "preferences.ini"

# Each app: its name, the files of a document of another program, the
# extensions of its documents and its templates, the element of a page
# number, a sheet or a slide, the action that adds one, the key of its preference, and the
# rows of the inventory: recent files, versions, Rename, save as template,
# the chooser and the preference.
with zipfile.ZipFile(ROOT / "corpus" / "fixtures" / "odf" / "plain.odt") as plain:
    PLAIN_ODT = {n: plain.read(n) for n in plain.namelist()}
    PLAIN_ODT["mimetype"] = PLAIN_ODT["mimetype"].decode()

APPS = [
    ("Writer", PLAIN_ODT, "odt", "ott", "<text:page-number", "insert-page-number", "new-documents",
     ("W037", "W022", "W021", "W023", "W018", "W019")),
    ("Tables", FOREIGN_ODS, "ods", "ots", "<table:table ", "add-sheet", "new-spreadsheets",
     ("T037", "T024", "T023", "T025", "T020", "T021")),
    ("Slides", FOREIGN_ODP, "odp", "otp", "<draw:page ", "new-slide", "new-presentations",
     ("S034", "S025", "S024", "S017", "S017", "S020")),
]


def parts(path, element):
    """How many page numbers, sheets or slides the file at `path` has, or 0 while it is
    being written."""
    try:
        with zipfile.ZipFile(path) as package:
            return package.read("content.xml").decode().count(element)
    except (zipfile.BadZipFile, KeyError, OSError):
        return 0


def versions():
    """Why each version was kept: the end of its file name."""
    found = (DATA / "desk" / "versions").glob("*/*")
    return sorted(p.stem.split("-", 2)[2] for p in found if p.is_file())


def activate(name, action):
    """Runs the action `action` of the first window of Desk `name`."""
    subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", f"br.com.brahm.Desk.{name}",
            "--object-path", f"/br/com/brahm/Desk/{name}/window/1",
            "--method", "org.gtk.Actions.Activate", action, "[]", "{}",
        ],
        check=True, capture_output=True,
    )


def is_on(name, action):
    """Whether the first window of Desk `name` has the action `action`,
    turned on: the bus gives an error for one it does not have."""
    told = subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", f"br.com.brahm.Desk.{name}",
            "--object-path", f"/br/com/brahm/Desk/{name}/window/1",
            "--method", "org.gtk.Actions.Describe", action,
        ],
        capture_output=True, text=True,
    )
    return told.stdout.startswith("((true,")


def life_of_a_file(work, app_row):
    name, files, extension, template, element, add, preference, rows = app_row
    recent, older, rename, save_as, chooser, preferred = rows
    binary = f"desk-{name.lower()}"
    shutil.rmtree(DATA / "desk" / "versions", ignore_errors=True)
    path = work / f"Trip.{extension}"
    with zipfile.ZipFile(path, "w") as package:
        for part, data in files.items():
            package.writestr(part, data, zipfile.ZIP_STORED if part == "mimetype" else zipfile.ZIP_DEFLATED)
    before = parts(path, element)

    def start(*arguments):
        process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), *arguments])
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its window", lambda: showing_named(app, "Main Menu"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", binary, "windowfocus", "--sync"],
            check=True, capture_output=True,
        )
        return process, app

    def made(app):
        """A new document with the page number, the sheets or the slides
        of the template."""
        if name == "Writer":
            return any("1Chapter" in text_of(n) for n in walk(app) if n.get_role_name() == "text")
        if name == "Slides":
            return showing_named(app, f"Slide {before + 1}")
        return any(f"of {before + 1})" in (n.get_description() or "") for n in walk(app))

    process, app = start(str(path))
    try:
        listed = DATA / "recently-used.xbel"
        wait_for("the recent files", lambda: listed.exists() and path.as_uri() in listed.read_text())
        check(f"a file that Desk {name} opens is among the recent files ({recent})", True)
        subprocess.run(
            [
                "gdbus", "call", "--session", "--dest", f"br.com.brahm.Desk.{name}",
                "--object-path", f"/br/com/brahm/Desk/{name}",
                "--method", "org.gtk.Actions.Activate", "clear-recent", "[]", "{}",
            ],
            check=True, capture_output=True,
        )
        wait_for("the list cleared", lambda: path.as_uri() not in listed.read_text())
        check(f"Clear List of Desk {name} takes it out of them ({recent})", path.is_file())

        activate(name, add)
        wait_for("the file to save itself", lambda: parts(path, element) == before + 1)
        press("ctrl+s")
        wait_for("a version kept", lambda: versions() == ["opened", "saved"])
        activate(name, "versions")
        wait_for("the versions", lambda: showing_named(app, "When the document was opened"))
        # The oldest is the last: the file as it was opened.
        restore = [n for n in walk(app) if n.get_name() == "Restore" and n.get_role_name() == "button"]
        restore[-1].do_action(0)
        wait_for("the file as it was opened", lambda: parts(path, element) == before)
        check(f"Browse Versions of Desk {name} puts an older version back ({older}, DOC-11)", True)

        activate(name, "rename")
        wait_for("the field of the name", lambda: showing_named(app, "Name"))
        type_text("Journey")
        press("Return")
        renamed = work / f"Journey.{extension}"
        wait_for("the new name", lambda: renamed.is_file() and not path.exists())
        check(f"Rename of Desk {name} renames the file ({rename})", True)

        activate(name, add)
        wait_for("the renamed file to save itself", lambda: parts(renamed, element) == before + 1)
        activate(name, "save-as-template")
        wait_for("Save as Template", lambda: showing_named(app, "Save as Template"))
        press("Return")
        wait_for("the name of the template", lambda: showing_named(app, "Add to Template Chooser"))
        press("Return")
        kept = DATA / "desk" / "templates" / f"Journey.{template}"
        wait_for("the template in My Templates", kept.is_file)
        with zipfile.ZipFile(kept) as package:
            media_type = package.read("mimetype").decode()
        check(
            f"Save as Template of Desk {name} adds a template of its kind to My Templates ({save_as}, SF-13 AC-13)",
            media_type == files["mimetype"] + "-template",
        )

        press("ctrl+shift+n")
        wait_for("the chooser of a new window", lambda: showing_named(app, "My Templates"))
        press_card(walk(app), "Journey")
        wait_for("a new document from it", lambda: showing_named(app, "My Templates") is None and made(app))
        check(f"a template of My Templates starts a new document in Desk {name} ({chooser}, SF-13 AC-13)", True)
    finally:
        process.terminate()
        process.wait(timeout=10)

    # The preference of the app, which the others do not read.
    PREFERENCES.parent.mkdir(parents=True, exist_ok=True)
    PREFERENCES.write_text(f"[window]\n{preference}=mine:Journey\n")
    process, app = start()
    try:
        on = [action for action in (add, "undo", "save-as-template") if is_on(name, action)]
        check(f"the commands of a document of Desk {name} are off in the chooser ({chooser}): {on or 'all'}", not on)
        press("ctrl+n")
        wait_for("a new document from the template chosen", lambda: made(app))
        wait_for("the commands of the document", lambda: is_on(name, add) and is_on(name, "save-as-template"))
        check(f"Ctrl+N of Desk {name} starts from the template of its preference ({preferred}, SF-13 AC-14)", True)
    finally:
        process.terminate()
        process.wait(timeout=10)
        PREFERENCES.unlink()


def moves(work, name, path, edit, title):
    """Move To takes the file of a document to another folder, and the
    document keeps saving it there; one never saved is saved (SF-13
    AC-9)."""
    binary = f"desk-{name.lower()}"
    folder = work / "Trips"
    folder.mkdir(exist_ok=True)
    # The file dialog of GTK, which is on the accessibility bus with the app.
    env = dict(os.environ, GDK_DEBUG="no-portals")
    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary), str(path)], env=env)
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its document", lambda: showing_named(app, path.name) or showing_named(app, path.stem))
        activate(name, "move-to")
        pick(app, "Move To", "Move", folder)
        moved = folder / path.name
        wait_for("the file in the folder", lambda: moved.is_file() and not path.exists())
        check(f"Move To of Desk {name} takes the file to another folder ({title}, SF-13 AC-9)", True)
        before = moved.stat().st_mtime_ns
        activate(name, edit)
        wait_for("the file saved in its folder", lambda: moved.stat().st_mtime_ns != before)
        check(f"and the document of Desk {name} is saved there", not path.exists())
    finally:
        process.terminate()
        process.wait(timeout=10)


def moves_a_new_document(name, title):
    """Move To of a document never saved asks where to save it, as Numbers
    and Keynote 16.0 do (NXVI-03, KXVI-04)."""
    binary = f"desk-{name.lower()}"
    env = dict(os.environ, GDK_DEBUG="no-portals")
    process = subprocess.Popen([str(ROOT / "target" / "debug" / binary)], env=env)
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its window", lambda: showing_named(app, "Main Menu"))
        start_blank(name)
        activate(name, "move-to")
        wait_for("the dialog Save", lambda: any(
            n.get_name() == "Save" and n.get_role() != Atspi.Role.PUSH_BUTTON
            and n.get_state_set().contains(Atspi.StateType.SHOWING) for n in walk(app)))
        check(f"Move To of a new document of Desk {name} asks where to save it ({title})", True)
    finally:
        process.terminate()
        process.wait(timeout=10)


def changed_elsewhere(name, path, edit):
    """A file opens once, and one that another program changed while it was
    open is not saved over until the owner says so (DOC-03, DOC-11,
    D-108)."""
    binary = f"desk-{name.lower()}"
    command = [str(ROOT / "target" / "debug" / binary), str(path)]
    link = path.with_name("Link" + path.suffix)
    link.symlink_to(path)
    process = subprocess.Popen([command[0], str(link)])
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its document", lambda: is_on(name, "properties"))
        subprocess.run(command, check=True, timeout=20)
        time.sleep(1)
        tabs = [n for n in walk(app) if n.get_role() == Atspi.Role.PAGE_TAB and path.stem in (n.get_name() or "")]
        check(f"a file open in Desk {name} does not open again beside itself (DOC-03, D-108)", len(tabs) < 2)

        # The first save keeps the file as it was opened, and the link it
        # was opened by.
        before = path.read_bytes()
        activate(name, edit)
        wait_for("the first save", lambda: path.read_bytes() != before)
        check(f"Desk {name} saves a document opened by a link in its file (DOC-11)", link.is_symlink())
        time.sleep(1)
        # The same package, with a comment that Desk does not write.
        shutil.copyfile(path, path.with_suffix(".other"))
        with zipfile.ZipFile(path.with_suffix(".other"), "a") as package:
            package.comment = b"another program"
        other = path.with_suffix(".other").read_bytes()
        path.with_suffix(".other").replace(path)
        activate(name, edit)
        said = f"“{path.name}” Was Changed by Another Program"
        wait_for("the notice of the other program", lambda: showing_named(app, said))
        check(f"Desk {name} does not save over what another program wrote (DOC-11, D-108)", path.read_bytes() == other)
        press("Escape")
        wait_for("the notice to close", lambda: showing_named(app, said) is None)
        activate(name, "save")
        over = wait_for("Save Over", lambda: next(
            (n for n in walk(app) if n.get_name() == "Save Over" and n.get_n_actions() > 0), None))
        over.do_action(0)
        wait_for("the file saved over", lambda: path.read_bytes() != other)
        kept = [p.read_bytes() for p in (DATA / "desk" / "versions").glob("*/*") if p.is_file()]
        check(f"and once Desk {name} is told to, what it replaces is a version", other in kept)
        after = path.read_bytes()
        activate(name, edit)
        wait_for("the document to save itself again", lambda: path.read_bytes() != after)
    finally:
        process.terminate()
        process.wait(timeout=10)


def read_only(name, path, edit):
    """A read-only file is not saved over, and Save asks for another
    (DOC-09, DOC-11)."""
    binary = f"desk-{name.lower()}"
    path.chmod(0o444)
    before = path.read_bytes()
    process = subprocess.Popen(
        [str(ROOT / "target" / "debug" / binary), str(path)], env=dict(os.environ, GDK_DEBUG="no-portals"))
    try:
        app = wait_for(f"Desk {name}", lambda: app_named(binary))
        wait_for("its document", lambda: is_on(name, "properties"))
        activate(name, edit)
        # Longer than the pause after which a document saves itself.
        time.sleep(4)
        check(f"Desk {name} does not save over a read-only file (DOC-11)", path.read_bytes() == before)
        activate(name, "save")
        wait_for("the dialog Save", lambda: any(
            n.get_name() == "Save" and n.get_role() != Atspi.Role.PUSH_BUTTON
            and n.get_state_set().contains(Atspi.StateType.SHOWING) for n in walk(app)))
        check("and Save asks for another file (DOC-09)", True)
    finally:
        process.terminate()
        process.wait(timeout=10)


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-files-"))
    try:
        for row in APPS:
            life_of_a_file(work, row)
        moves(work, "Tables", work / "Journey.ods", "add-sheet", "T200")
        moves(work, "Slides", work / "Journey.odp", "new-slide", "S201")
        letter = work / "Letter.odt"
        subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
        moves(work, "Writer", letter, "insert-table", "W180")
        for name, moved, edit in (("Tables", "Journey.ods", "add-sheet"), ("Writer", "Letter.odt", "insert-table")):
            changed_elsewhere(name, work / "Trips" / moved, edit)
            read_only(name, work / "Trips" / moved, edit)
        for name, title in (("Tables", "T200"), ("Slides", "S201"), ("Writer", "W180")):
            moves_a_new_document(name, title)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

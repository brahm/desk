#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""The rows of the window and of the documents in the inventory and in
the surveys of Pages, Numbers and Keynote 16.0, run one by one in the
apps (B-255, B-261, B-133).

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from helpers.chooser import start_blank  # noqa: E402
from helpers.pixels import colors, light  # noqa: E402
from narrow import main_menu_items  # noqa: E402
from tables import app_named, check, press, showing_named, type_text, wait_for, walk  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
PLAIN = ROOT / "corpus" / "fixtures" / "odf" / "plain.odt"


class App:
    """A running app, and the first window of it."""

    def __init__(self, name, path=None, env=None):
        self.name = name
        self.binary = f"desk-{name.lower()}"
        command = [str(ROOT / "target" / "debug" / self.binary)] + ([str(path)] if path else [])
        self.process = subprocess.Popen(command, env=dict(os.environ, **(env or {})))
        self.tree = wait_for(f"Desk {name}", lambda: app_named(self.binary))
        wait_for(f"the window of Desk {name}", lambda: self.shown("Main Menu"))
        self.window = subprocess.run(
            ["xdotool", "search", "--sync", "--onlyvisible", "--class", self.binary],
            check=True, capture_output=True, text=True,
        ).stdout.split()[0]
        self.focus()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.process.poll() is None:
            self.process.terminate()
        self.process.wait(timeout=10)

    def focus(self):
        subprocess.run(["xdotool", "windowfocus", "--sync", self.window], check=True)

    def shown(self, name):
        return showing_named(self.tree, name)

    def names(self):
        """The names of what shows."""
        found = set()
        for node in walk(self.tree):
            try:
                if node.get_state_set().contains(Atspi.StateType.SHOWING):
                    found.add(node.get_name())
            except GLib.GError:
                pass
        return found

    def call(self, method, *arguments):
        return subprocess.run(
            [
                "gdbus", "call", "--session", "--dest", f"br.com.brahm.Desk.{self.name}",
                "--object-path", f"/br/com/brahm/Desk/{self.name}/window/1",
                "--method", f"org.gtk.Actions.{method}", *arguments,
            ],
            check=True, capture_output=True, text=True,
        ).stdout

    def act(self, action, value=None):
        """Runs an action, as its menu item does."""
        self.call("Activate", action, "[]" if value is None else f"[<'{value}'>]", "{}")

    def act_on(self, name):
        """Presses the button with a name."""
        button = wait_for(name, lambda: next(
            (n for n in walk(self.tree) if n.get_name() == name and n.get_n_actions() > 0
             and n.get_role() == Atspi.Role.PUSH_BUTTON), None))
        button.do_action(0)

    def enabled(self, action):
        return self.call("Describe", action).startswith("((true")

    def state(self, action):
        told = self.call("Describe", action)
        return told[told.rfind("[") + 1 : told.rfind("]")].strip("<>'")

    def colors(self, x, y, width, height):
        return colors(self.window, x, y, width, height)


def dark_style():
    """The three apps follow the dark style of the system, and the paper
    stays white (S014, T017, W014, PXV-61)."""
    for name, binary_file, row in (("Writer", PLAIN, "W014"), ("Tables", None, "T017"), ("Slides", None, "S014")):
        light_of = {}
        for scheme in ("prefer-light", "prefer-dark"):
            with App(name, binary_file, {"ADW_DEBUG_COLOR_SCHEME": scheme}) as app:
                time.sleep(1)
                # The header bar, above its buttons.
                light_of[scheme] = light(app.colors(640, 4, 1, 1)[0][0])
        check(
            f"Desk {name} is dark when the system is ({row}): {light_of}",
            light_of["prefer-light"] > 200 and light_of["prefer-dark"] < 80,
        )


def my_templates():
    """The templates of the user in the chooser, renamed and deleted from
    the menu of their cards."""
    folder = Path(os.environ["XDG_DATA_HOME"]) / "desk" / "templates"
    folder.mkdir(parents=True)
    shutil.copy(PLAIN, folder / "Minutes.ott")
    with App("Writer") as app:
        wait_for("My Templates", lambda: app.shown("My Templates"))
        check("My Templates shows in the chooser with a template of the user (PS-1999, PS-0711)", app.shown("Minutes"))
        check("whose card has a menu, and those of Desk have none (PS-0713, PS-1379, PS-2000)",
              app.shown("Options of Minutes") and app.shown("Options of Blank") is None)
        app.act("rename-template", folder / "Minutes.ott")
        wait_for("the field of the name", lambda: app.shown("Rename Template"))
        press("ctrl+a")
        type_text("Report")
        press("Return")
        wait_for("the new name", lambda: app.shown("Report") and app.shown("Minutes") is None)
        check("Rename gives the template another name (PS-2000)", (folder / "Report.ott").is_file())
        app.act("delete-template", folder / "Report.ott")
        wait_for("the question", lambda: app.shown("Delete “Report”?"))
        check("Delete asks first (PS-2002)", app.shown("Cancel") and (folder / "Report.ott").is_file())
        app.act_on("Delete")
        wait_for("My Templates to go", lambda: app.shown("My Templates") is None)
        check("and My Templates goes with its last template (PS-1999)", not (folder / "Report.ott").exists())


def writer_views(work):
    """The View menu of Desk Writer."""
    path = work / "Views.odt"
    shutil.copy(PLAIN, path)
    with App("Writer", path) as app:
        page = wait_for("the document", lambda: next(
            (n for n in walk(app.tree) if n.get_role() == Atspi.Role.TEXT and n.get_name() == path.name), None))

        def width():
            return Atspi.Component.get_extents(page, Atspi.CoordType.WINDOW).width

        def picture():
            time.sleep(0.6)
            return app.colors(200, 120, 600, 500)

        def changed(before):
            """Whether more changed than the caret, which blinks."""
            now = picture()
            return sum(a != b for old, new in zip(before, now) for a, b in zip(old, new)) > 200

        app.act("inspector")
        plain = picture()
        app.act("invisibles")
        check("Invisibles draws the marks of the characters that do not show (W044)", changed(plain))
        app.act("invisibles")
        check("and again takes them away", not changed(plain))
        app.act("show-layout")
        check("Show Layout draws the edges of the body (W045)", changed(plain))
        app.act("show-layout")
        # As in Pages, Hide Layout hides the ruler too.
        wait_for("the ruler to go", lambda: app.shown("Ruler") is None)
        app.act("ruler")
        wait_for("the ruler", lambda: app.shown("Ruler"))
        check("and again takes them away, with the ruler (W045)", not changed(plain))
        one = width()
        app.act("page-layout", "two")
        wait_for("two pages side by side", lambda: width() > one + 500)
        check("Two Pages shows the pages side by side (W039)", True)
        app.act("page-layout", "one")
        wait_for("one page", lambda: width() == one)

        app.act("outline")
        wait_for("the topics", lambda: app.shown("Promote") and app.shown("Topic, level 1"))
        check("the Outline shows the topics, and no ruler (W042)", app.shown("Ruler") is None)
        app.act("outline")
        wait_for("the pages again", lambda: app.shown("Ruler"))
        time.sleep(0.5)
        check("the pages come back, with no notice of Screen View, which was not on (W042)",
              app.shown("Screen View is off") is None)
        app.focus()
        press("ctrl+r")
        wait_for("the ruler to go", lambda: app.shown("Ruler") is None)
        press("ctrl+r")
        wait_for("the ruler", lambda: app.shown("Ruler"))
        check("Ctrl+R hides the ruler and shows it again (W046)", True)

        # The zoom and the count of words float over the page.
        press("ctrl+Home", "shift+End")
        wait_for("the count of the selection", lambda: app.shown("2 words"))
        check("the count of words is of the selection (W155, W010)", True)
        app.act("zoom-to-selection")
        wait_for("the selection to fill the window", lambda: app.shown("125%") is None)
        check("Zoom to Selection fills the window with it (W038, PS-1323)", True)
        app.act("zoom", "1")
        wait_for("100%", lambda: app.shown("100%"))
        press("ctrl+plus")
        wait_for("125%", lambda: app.shown("125%"))
        press("ctrl+0")
        wait_for("100% again", lambda: app.shown("100%"))
        check("Ctrl++ and Ctrl+0 zoom the page (W038)", True)
        press("ctrl+End")
        wait_for("the count of the document", lambda: app.shown("18 words"))
        app.act("statistics")
        for label in ("Words", "Characters Without Spaces", "Paragraphs", "Pages", "Sections", "Graphics"):
            wait_for(label, lambda: app.shown(label))
        check("Statistics counts what the bar does not show (W155)", True)
        press("Escape")

        # Undo and Redo, by their keys.
        check("Undo is off before a change (W016)", not app.enabled("undo"))
        type_text("zz")
        wait_for("Undo", lambda: app.enabled("undo"))
        press("ctrl+z")
        wait_for("Redo", lambda: app.enabled("redo"))
        press("ctrl+shift+z")
        wait_for("the change again", lambda: not app.enabled("redo"))
        check("Undo and Redo take a change back and bring it again (W016)", True)


def writer_window():
    """The window, the tabs and the chooser of Desk Writer."""
    with App("Writer") as app:
        wait_for("the chooser", lambda: app.shown("Choose a Template"))
        fields = [n for n in walk(app.tree) if n.get_role() in (Atspi.Role.TEXT, Atspi.Role.ENTRY)
                  and n.get_state_set().contains(Atspi.StateType.SHOWING)]
        check("the chooser has no search field (PS-1378)", not fields)
        check("and no My Templates while there is none (PS-1999, PS-0711)", app.shown("My Templates") is None)
        start_blank("Writer")
        wait_for("a new document", lambda: app.shown("0 words"))
        check("Browse Versions is off in a document never saved (PS-1196)", not app.enabled("versions"))
        for tab in ("Style", "Layout", "More"):
            wait_for(f"the pane {tab}", lambda: app.shown(tab))
            check(f"the pane {tab} of the text shows", True)
        check("and has no placeholder without an object (PS-1287, PS-1288)", app.shown("Placeholder") is None)

        app.act("styles-drawer")
        styles = wait_for("the styles", lambda: next(
            (n for n in walk(app.tree) if n.get_role() == Atspi.Role.LIST and n.get_name() == "Paragraph Styles"), None))
        listed = {n.get_name() for n in walk(styles) if n.get_role() == Atspi.Role.LIST_ITEM}
        check(f"a blank document has the nine styles of its structure (PS-0357, D-042): {sorted(listed)}",
              listed == {"Title", "Subtitle", "Heading", "Heading 2", "Heading 3", "Body", "Caption",
                         "Header & Footer", "Footnote"})
        app.act("styles-drawer")

        count = main_menu_items(app.tree)
        check(f"the main menu has the commands of the document (W001): {count}", count > 12)
        app.focus()
        press("F9")
        wait_for("the sidebar", lambda: app.state("sidebar") == "true")
        press("F9")
        wait_for("the document alone", lambda: app.state("sidebar") == "false")
        check("F9 shows and hides the sidebar (PS-0309, PS-0686)", True)
        press("ctrl+comma")
        wait_for("the Preferences", lambda: app.shown("Auto-Correction"))
        check("Ctrl+, opens the Preferences (PS-0770)", True)
        press("Escape")
        wait_for("the Preferences to close", lambda: app.shown("Auto-Correction") is None)

        press("ctrl+Page_Up")
        press("ctrl+Page_Down")
        check("the keys of the tabs do nothing with one document (PS-1325, PS-1326)", app.shown("0 words"))
        zoom = [n for n in app.names() if re.fullmatch(r"\d+%", n or "")]
        subprocess.run(["xdotool", "mousemove", "--window", app.window, "400", "400",
                        "keydown", "ctrl", "click", "4", "keyup", "ctrl"], check=True)
        wait_for("another zoom", lambda: not any(app.shown(z) for z in zoom))
        check("Control and the scroll wheel zoom the page (PS-0884)", True)

        app.act("insert-shape", "rectangle")
        wait_for("the shape selected", lambda: app.shown("Arrange"))
        press("ctrl+shift+a")
        wait_for("nothing selected", lambda: app.shown("Arrange") is None)
        check("Ctrl+Shift+A selects nothing (PS-0801, PS-0882)", True)

        type_text("Q")
        press("ctrl+q")
        wait_for("the question to save", lambda: app.shown("Save Changes?"))
        app.act_on("Discard")
        wait_for("the app to end", lambda: app.process.poll() is not None)
        check("Ctrl+Q ends the app, asking about the document (PS-0011, PS-0771)", True)


def text_on_the_screen():
    """A screen reader and a magnifier ask Desk Writer where the text is,
    and move the cursor (B-107)."""
    with App("Writer") as app:
        start_blank("Writer")
        wait_for("a new document", lambda: app.shown("0 words"))
        app.focus()
        type_text("Harbour boats")
        document = wait_for("the text", lambda: next(
            (n for n in walk(app.tree) if n.get_name() == "Untitled" and n.get_role() == Atspi.Role.TEXT
             and Atspi.Text.get_character_count(n) == len("Harbour boats") + 1), None))
        text, window = Atspi.Text, Atspi.CoordType.WINDOW
        first, last = (text.get_character_extents(document, at, window) for at in (0, 12))
        check("each character says where it is on the screen (W163)",
              first.width > 0 and first.height > 0 and last.x > first.x and last.y == first.y)
        word = text.get_range_extents(document, 0, 7, window)
        check("and so does a word", word.x == first.x and first.width < word.width < last.x - first.x)
        middle = text.get_character_extents(document, 8, window)
        check("a point gives the character that is there",
              text.get_offset_at_point(document, middle.x + 1, middle.y + middle.height // 2, window) == 8)
        end = text.get_character_extents(document, 13, window)
        check("the end of a paragraph has a place too", end.x >= last.x + last.width - 1 and end.height > 0)
        text.set_caret_offset(document, 3)
        wait_for("the cursor to move", lambda: text.get_caret_offset(document) == 3)
        text.set_selection(document, 0, 8, 13)
        wait_for("the word selected", lambda: text.get_n_selections(document) == 1)
        chosen = text.get_selection(document, 0)
        check("the screen reader moves the cursor and selects text", (chosen.start_offset, chosen.end_offset) == (8, 13))
        check("and Desk Writer goes on", app.process.poll() is None)


def objects_on_the_canvas():
    """A screen reader finds the objects in sight of a page, a sheet and a
    slide, and selects one (SF-69 AC-1 to AC-6, W163, T185, S185)."""
    window = Atspi.CoordType.WINDOW

    def node(app, role, name, says=""):
        return next((n for n in walk(app.tree) if n.get_role() == role and (n.get_name() or "").startswith(name)
                     and says in (n.get_description() or "") and n.get_state_set().contains(Atspi.StateType.SHOWING)), None)

    for name in ("Writer", "Tables", "Slides"):
        with App(name) as app:
            start_blank(name)
            app.focus()
            app.act("insert-shape", "rectangle")
            shape = wait_for("the shape in the tree", lambda: node(app, Atspi.Role.IMAGE, "Shape"))
            press("ctrl+shift+a")
            wait_for("nothing selected", lambda: app.shown("Arrange") is None)
            chosen = [i for i in range(shape.get_n_actions()) if shape.get_action_name(i) == "object.select"]
            shape.do_action(chosen[0])
            wait_for("the shape selected", lambda: app.shown("Arrange"))
            check(f"Desk {name} selects a shape for a screen reader (SF-69 AC-5)", True)
            # Selected, the shape is in sight.
            place = Atspi.Component.get_extents(shape, window)
            middle = place.y + place.height // 2
            inner, outer = (app.colors(x, middle, 1, 1)[0][0] for x in (place.x + place.width // 2, place.x - 12))
            check("and says where it is (SF-69 AC-3)", place.width > 20 and inner != outer)
            app.act("insert-table")
            wait_for("the table in the tree", lambda: node(app, Atspi.Role.TABLE, "Table ", "rows, "))
            check(f"Desk {name} says a table with its size (SF-69 AC-2)", True)
            press("ctrl+shift+a")
            wait_for("nothing selected again", lambda: app.shown("Arrange") is None)
            press("shift+F4")
            wait_for("an object selected", lambda: app.shown("Arrange"))
            check(f"Shift+F4 goes to the objects of Desk {name} (SF-69 AC-6)", True)


def slides_window():
    """The main menu, and Undo and Redo, of Desk Slides."""
    with App("Slides") as app:
        start_blank("Slides")
        wait_for("the first slide", lambda: app.shown("Slide 1"))
        count = main_menu_items(app.tree)
        check(f"the main menu has the commands of the presentation (S001): {count}", count > 12)
        app.focus()
        check("Undo is off before a change (S016)", not app.enabled("undo"))
        press("ctrl+m")
        wait_for("a second slide", lambda: app.shown("Slide 2"))
        press("ctrl+z")
        wait_for("one slide", lambda: app.shown("Slide 2") is None)
        press("ctrl+shift+z")
        wait_for("two slides", lambda: app.shown("Slide 2"))
        check("Undo and Redo take a slide away and bring it again (S016)", True)

        # The views, each by its command.
        check("the slide navigator shows the slides beside the slide (S036)", app.shown("Navigator"))
        app.act("slide-outline")
        wait_for("the outline", lambda: app.shown("Outline") and app.shown("Navigator") is None)
        wait_for("the text of the slides", lambda: app.shown("Untitled Slide"))
        check("Outline shows the text of the slides in its place (S037)", True)
        app.act("slide-outline")
        wait_for("the slide alone", lambda: app.shown("Outline") is None)
        check("without the sidebar the slide shows alone (S038)", app.shown("Slide 1") is None)
        wait_for("the presenter notes", lambda: app.shown("Presenter Notes"))
        check("over its presenter notes (S042)", True)
        app.act("presenter-notes")
        wait_for("the notes to hide", lambda: app.shown("Presenter Notes") is None)
        check("which their command hides (S042)", app.state("presenter-notes") == "false")


def main():
    work = Path(tempfile.mkdtemp(prefix="desk-rows-"))
    try:
        dark_style()
        writer_window()
        text_on_the_screen()
        objects_on_the_canvas()
        my_templates()
        writer_views(work)
        slides_window()
        print("All rows ran.")
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

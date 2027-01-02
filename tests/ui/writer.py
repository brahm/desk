# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives Desk Writer and checks it through the accessibility tree, as a
screen reader sees it: it opens a document, reads its text and cursor,
types, undoes and saves.

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus. It reads with PyGObject and the AT-SPI typelib (gir1.2-atspi-2.0)
and types with xdotool.
"""

import atexit
import ctypes
import os
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
WRITER = ROOT / "target" / "debug" / "desk-writer"
CONVERT = ROOT / "target" / "debug" / "desk-convert"
FIXTURE = ROOT / "corpus" / "fixtures" / "pages" / "est-02-landscape-letter.pages"
TIMEOUT = 20


def wait_for(what, find):
    """Calls find until it returns something true, or fails. A node that
    goes away while find reads the tree, as the widgets of a closing tab
    do, makes it look again."""
    deadline = time.monotonic() + TIMEOUT
    while time.monotonic() < deadline:
        try:
            found = find()
        except GLib.GError:
            found = None
        if found:
            return found
        time.sleep(0.2)
    fail(f"{what} did not happen")


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def walk(node, depth=0):
    # The popovers of the Format pane hang from its rows, deep in the
    # Inspector: the Collections of the Fonts popover are 44 levels down.
    yield node
    if depth > 60:
        return
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            yield from walk(child, depth + 1)


def app_named(name):
    desktop = Atspi.get_desktop(0)
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app is not None and app.get_name() == name:
            return app
    return None


def find(app, role, name=None):
    for node in walk(app):
        if node.get_role() == role and (name is None or node.get_name() == name):
            return node
    return None


def find_named(app, name):
    for node in walk(app):
        if node.get_name() == name:
            return node
    return None


def showing(node):
    return node is not None and node.get_state_set().contains(Atspi.StateType.SHOWING)


def text_of(node):
    return Atspi.Text.get_text(node, 0, Atspi.Text.get_character_count(node))


def caret_of(node):
    return Atspi.Text.get_caret_offset(node)


# The keysyms of the function keys.
FUNCTION_KEYS = {f"F{n}": 0xFFBD + n for n in range(1, 13)}


def press(*keys):
    for key in keys:
        if key in FUNCTION_KEYS:
            # The xdotool of Ubuntu 26.10 sends a function key with Alt,
            # at the level of the key that has the same keysym; AT-SPI
            # sends it plain.
            Atspi.generate_keyboard_event(FUNCTION_KEYS[key], None, Atspi.KeySynthType.SYM)
            time.sleep(0.08)
        else:
            subprocess.run(["xdotool", "key", key], check=True)
            time.sleep(0.08)
    time.sleep(0.3)


def libx11():
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XGetKeyboardMapping.restype = ctypes.POINTER(ctypes.c_ulong)
    x11.XGetKeyboardMapping.argtypes = [ctypes.c_void_p, ctypes.c_ubyte, ctypes.c_int, ctypes.POINTER(ctypes.c_int)]
    x11.XChangeKeyboardMapping.argtypes = [
        ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_ulong), ctypes.c_int
    ]
    x11.XDisplayKeycodes.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int)]
    x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
    x11.XFree.argtypes = [ctypes.c_void_p]
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    return x11


def keysym_of(char):
    """The keysym of a letter: its code for one of Latin-1, and its code
    above 0x1000000 for the others."""
    code = ord(char)
    return code if 0xA0 <= code <= 0xFF else 0x1000000 + code


def change_keys(bind, unbind=()):
    """Puts each letter of bind on a spare key of its own, and takes the
    letters off the keys of unbind. Returns the keys it bound, by letter,
    with None for a letter the map already had."""
    x11 = libx11()
    display = x11.XOpenDisplay(None)
    if not display:
        fail("no X display to bind the letters on")
    bound = {}
    try:
        low, high = ctypes.c_int(), ctypes.c_int()
        x11.XDisplayKeycodes(display, ctypes.byref(low), ctypes.byref(high))
        count = high.value - low.value + 1
        per = ctypes.c_int()
        keymap = x11.XGetKeyboardMapping(display, low.value, count, ctypes.byref(per))
        if not keymap or per.value < 1:
            fail("no keyboard map to bind the letters on")
        keys = [
            [keymap[key * per.value + level] for level in range(per.value)] for key in range(count)
        ]
        x11.XFree(keymap)
        spare = [low.value + key for key, syms in enumerate(keys) if not any(syms)]
        present = {sym for syms in keys for sym in syms}
        for char in sorted(bind):
            if keysym_of(char) in present:
                bound[char] = None
                continue
            if not spare:
                fail(f"no spare key for {char!r}")
            key = spare.pop()
            levels = min(per.value, 2)
            syms = (ctypes.c_ulong * per.value)(*([keysym_of(char)] * levels))
            x11.XChangeKeyboardMapping(display, key, per.value, syms, 1)
            bound[char] = key
        for key in unbind:
            x11.XChangeKeyboardMapping(display, key, per.value, (ctypes.c_ulong * per.value)(), 1)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)
    return bound


# The letters bind_letters put on keys, with their keys.
BOUND = {}

# The letters the tests type that a keyboard map of English lacks. They are
# bound before the app starts, so that it has them in its map from the
# first key it reads.
LETTERS = "ãç"


def bind_letters(text):
    """Puts each letter of text that the keyboard map lacks, as ã, on a
    spare key of its own, as a keyboard of that language has it. Left to
    itself xdotool binds such a letter to a spare key just before it
    presses it, and the app can read the press with the map it had before,
    so the letter is lost."""
    missing = {char for char in text if not char.isascii()} - BOUND.keys()
    if not missing:
        return
    if not BOUND:
        atexit.register(lambda: change_keys((), [key for key in BOUND.values() if key]))
    BOUND.update(change_keys(missing))
    # An app already running reads the new map when the server tells it
    # the map changed.
    time.sleep(0.5)


def type_text(text):
    """Types text as a keyboard would."""
    bind_letters(text)
    subprocess.run(["xdotool", "type", "--delay", "60", text], check=True)
    time.sleep(0.3)


def check(what, condition):
    if not condition:
        fail(what)
    print(f"ok - {what}")


def main():
    bind_letters(LETTERS)
    work = Path(tempfile.mkdtemp(prefix="desk-ui-"))
    letter = work / "Letter.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    # The table of replacements is off on a new install, as in Pages; the
    # test turns it on as a user would. The windows open at 100 %, which
    # the places the test clicks are measured at.
    config = Path(os.environ["XDG_CONFIG_HOME"]) / "desk"
    config.mkdir(parents=True, exist_ok=True)
    (config / "preferences.ini").write_text("[editing]\nreplace-text=true\n[rulers]\nzoom=100\n")
    # The buttons of the window are those of GNOME, Close alone, which the
    # narrow window is measured with (GNM-01).
    gtk = Path(os.environ["XDG_CONFIG_HOME"]) / "gtk-4.0"
    gtk.mkdir(parents=True, exist_ok=True)
    (gtk / "settings.ini").write_text("[Settings]\ngtk-decoration-layout=appmenu:close\n")
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Letter.odt"),
        )
        check("the document is named after its file", document.get_name() == "Letter.odt")
        check(
            "a screen reader reads the text of the document",
            text_of(document) == "US Letter, landscape\n",
        )
        check("the cursor starts at the start", caret_of(document) == 0)

        # The document has the keyboard when it opens; the window takes it
        # from the display, which has no window manager to give it.
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Letter.odt", "windowfocus", "--sync"],
            check=True,
        )
        check("the document has the keyboard", document.get_state_set().contains(Atspi.StateType.FOCUSED))
        press("ctrl+End")
        check("the cursor moves to the end", caret_of(document) == len("US Letter, landscape"))
        type_text(" ação")
        wait_for(
            "the typed text in the accessibility tree",
            lambda: text_of(document) == "US Letter, landscape ação\n",
        )
        check("typing with accents reaches the screen reader", True)
        check("the cursor follows the typing", caret_of(document) == len("US Letter, landscape ação"))

        press("shift+Home")
        selection = Atspi.Text.get_selection(document, 0)
        check(
            "the selection reaches the screen reader",
            (selection.start_offset, selection.end_offset) == (0, len("US Letter, landscape ação")),
        )

        # Bold is in the Font group of the Format pane (step 2 of M+).
        show_inspector(app, True)
        bold = wait_for(
            "the Bold button of the Format pane",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.TOGGLE_BUTTON
                    and n.get_name() == "Bold"
                    and showing(n)
                ),
                None,
            ),
        )
        check("the Bold button is named", bold is not None)
        press("ctrl+b")
        wait_for("Bold to turn on", lambda: bold.get_state_set().contains(Atspi.StateType.PRESSED))
        check("Ctrl+B turns Bold on for the selection", True)
        press("ctrl+z")
        wait_for("Bold to turn off", lambda: not bold.get_state_set().contains(Atspi.StateType.PRESSED))
        check("Undo takes Bold back", True)
        show_inspector(app, False)

        press("End", "ctrl+z")
        wait_for(
            "the undone text in the accessibility tree",
            lambda: text_of(document) == "US Letter, landscape\n",
        )
        check("Undo takes the typing back", True)

        press("ctrl+shift+z")
        wait_for("Redo", lambda: text_of(document) == "US Letter, landscape ação\n")
        check("Redo brings it back", True)

        press("ctrl+s")

        def saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    return "ação" in package.read("content.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False

        wait_for("the saved file", saved)
        check("Save writes the text to the file, which is one file and no folder (W025)", letter.is_file())
        with zipfile.ZipFile(letter) as package:
            check("the file has a preview", "Thumbnails/thumbnail.png" in package.namelist())
        frame = find(app, Atspi.Role.FRAME)
        check("the title no longer marks changes", frame and frame.get_name() == "Letter.odt")

        # The ruler shows in a word processing document, and Ctrl+R hides
        # it (INT-17).
        check("the ruler shows", showing(find_named(app, "Ruler")))
        press("ctrl+r")
        wait_for("the ruler to hide", lambda: not showing(find_named(app, "Ruler")))
        check("Ctrl+R hides the ruler", True)
        press("ctrl+r")
        wait_for("the ruler to show again", lambda: showing(find_named(app, "Ruler")))
        check("Ctrl+R shows it again", True)

        # Tab types a tab, which goes to the next stop (FMT-16).
        press("ctrl+End", "Tab")
        type_text("x")
        wait_for(
            "the tab in the accessibility tree",
            lambda: text_of(document) == "US Letter, landscape ação\tx\n",
        )
        check("Tab types a tab", True)

        # "1. " at the start of a paragraph starts a numbered list, whose
        # marker goes (LST-01), and Return on an empty item ends it.
        press("Return")
        type_text("1. one")
        press("Return")
        wait_for(
            "the item of the list in the accessibility tree",
            # Capitals are not fixed on a new install, as in Pages (TXT-07).
            lambda: text_of(document) == "US Letter, landscape ação\tx\none\n\n",
        )
        check("a marker starts a list", True)

        # The Inspector shows the list (LST-02) and the effects of the text
        # (FMT-10, FMT-21).
        show_inspector(app, True)
        wait_for("the list in the Inspector", lambda: showing(find_named(app, "Indent Level")))
        check("the Inspector shows the level of the item", True)
        # Alt+Shift+Right indents the item alone, as Option-Tab does in
        # Pages, since Alt+Tab switches windows in GNOME (LST-02).
        level = spin_of(app, "Indent Level")
        press("alt+shift+Right")
        wait_for("the item to go a level in", lambda: Atspi.Value.get_current_value(level) == 2)
        press("alt+shift+Left")
        wait_for("the item to come back", lambda: Atspi.Value.get_current_value(level) == 1)
        check("Alt+Shift+Right and Alt+Shift+Left change the level of the item (LST-02)", True)
        press("Return")
        wait_for("the list to end", lambda: not showing(find_named(app, "Indent Level")))
        check("Return on an empty item ends the list", True)
        # The Font group has the Type row, and its Advanced Options
        # hold character spacing, the baseline and capitalization (B-019).
        advanced = wait_for(
            "the Advanced Options of the Font group",
            lambda: inspector_node(app, "Advanced Options", lambda n: n.get_role() == Atspi.Role.LIST_ITEM),
        )
        # A row that unfolds has no action in the tree, so it is clicked.
        reveal(advanced, "Letter.odt")
        click_node(advanced, "Letter.odt")
        # None in the Colors popover of a color that can be off turns it
        # off, as its switch does (B-026).
        toggle_switch_row(app, "Character Background", "the background of the characters")

        def background_switch():
            node = inspector_node(app, "Character Background", lambda n: n.get_role() in SWITCHES)
            return node if node is not None and checked(node) else None

        switch = wait_for("the background of the characters to turn on", background_switch)
        colors = wait_for(
            "the Colors popover of the background",
            lambda: inspector_node(app, "Character Background: Color", has_action),
        )
        open_menu_button(colors)
        none = wait_for("None in the Colors popover", lambda: popover_button(app, "None"))
        Atspi.Action.do_action(none, 0)
        wait_for("None to turn the background off", lambda: not checked(switch) or None)
        check("None takes the background of the characters away (B-026)", True)
        for name in (
            "Type",
            "Character Spacing",
            "Baseline Shift",
            "Capitalization",
            "Border",
            "Hyphenate Words",
            "Hyphenate the Document",
            "Header Margin",
            "Space Between Notes",
            "Styles to Include",
        ):
            wait_for(f"{name} in the Inspector", lambda: inspector_node(app, name))
        wait_for("the Link popover of the More tab", lambda: link_node(app, "Make Links Inactive"))
        press("Escape")
        check("the Inspector shows spacing, hyphenation, borders and rules", True)
        check("the Inspector shows the headers and footers (EST-01)", True)
        check("the Inspector shows how notes show (EST-13)", True)
        check("the Inspector shows the table of contents and links (EST-23, EST-25)", True)
        show_inspector(app, False)

        # The Fonts popover has its effects and typography (INT-15,
        # FMT-08); it has no shortcut of its own (D-024).
        activate("fonts")
        wait_for("the Fonts popover", lambda: showing_named(app, "Ligatures"))
        check("win.fonts shows the Fonts popover (INT-15, IOP-06)", True)
        check("it has the shadow", showing_named(app, "Shadow") is not None)
        check(
            "it has the colors of the underline and the strikethrough (FMT-01, FMT-02)",
            showing_named(app, "Underline Color") is not None
            and showing_named(app, "Strikethrough Color") is not None,
        )
        check("it has the typography", True)
        press("Escape")

        # Ctrl+Shift+T shows the Styles page of the sidebar, with the style
        # of the paragraph chosen in its list (INT-18).
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Letter.odt", "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+shift+t")
        paragraphs = wait_for(
            "the Styles drawer",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.LIST
                    and n.get_name() == "Paragraph Styles"
                    and showing(n)
                ),
                None,
            ),
        )
        check("Ctrl+Shift+T shows the styles in the sidebar (INT-18)", True)
        chosen = [
            n
            for n in walk(paragraphs)
            if n.get_role() == Atspi.Role.LIST_ITEM
            and n.get_state_set().contains(Atspi.StateType.SELECTED)
        ]
        check("the style of the paragraph is chosen in the drawer", len(chosen) == 1)
        check("the character styles show", showing(find_named(app, "Character Styles")))
        press("ctrl+shift+t")

        # Smart quotes and the replacements of the table, as typed
        # (TXT-06, TXT-07).
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Letter.odt", "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+End")
        type_text('"hi" (c) ')
        wait_for(
            "the corrected text in the accessibility tree",
            lambda: text_of(document).endswith("\n\u201chi\u201d \u00a9 \n"),
        )
        check("quotes curl and (c) becomes a symbol (TXT-06, TXT-07)", True)

        # With text selected, Check Spelling looks only in it (TXT-10).
        type_text("qwzx vbnk plmo")
        wait_for("the misspelled words", lambda: "vbnk plmo" in text_of(document))
        press("ctrl+shift+Left", "ctrl+shift+Left")

        def selected():
            if Atspi.Text.get_n_selections(document) == 0:
                return None
            selection = Atspi.Text.get_selection(document, 0)
            return text_of(document)[selection.start_offset : selection.end_offset]

        wait_for("the last two words selected", lambda: selected() == "vbnk plmo")
        press("ctrl+semicolon")
        wait_for("the first mistake of the selection", lambda: selected() == "vbnk")
        press("ctrl+semicolon")
        wait_for("the next mistake of the selection", lambda: selected() == "plmo")
        press("ctrl+semicolon")
        time.sleep(0.5)
        check(
            "Check Spelling stays in the selected text (TXT-10)",
            selected() == "plmo",
        )
        press("End")

        # The Search Results page of the sidebar lists the matches as they
        # are typed (TXT-13).
        press("ctrl+alt+f")
        results = wait_for(
            "the Search sidebar",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.LIST
                    and n.get_name() == "Search Results"
                    and showing(n)
                ),
                None,
            ),
        )
        type_text("landscape")
        wait_for(
            "the match in the sidebar",
            lambda: sum(1 for n in walk(results) if n.get_role() == Atspi.Role.LIST_ITEM) == 1,
        )
        check("the Search sidebar lists the match", True)

        # Find & Replace replaces every match (TXT-12), from the bar that
        # Ctrl+F reveals.
        press("ctrl+f")
        bar = wait_for(
            "the Find & Replace bar",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_name() == "Find & Replace" and showing(n) and n.get_child_count() > 0
                ),
                None,
            ),
        )
        type_text("hi")
        press("ctrl+h")
        wait_for("the Replace field", lambda: showing(find_named(bar, "Replace All")))
        type_text("hello")
        replace_all = next(
            n
            for n in walk(bar)
            if n.get_role() == Atspi.Role.PUSH_BUTTON and n.get_name() == "Replace All"
        )
        Atspi.Action.do_action(replace_all, 0)
        wait_for(
            "the replaced text",
            lambda: "\u201chello\u201d" in text_of(document),
        )
        check("Replace All replaces the matches", True)
        press("Escape")

        # Ctrl+: shows Spelling and Grammar in the sidebar (TXT-10).
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Letter.odt", "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+colon")
        wait_for("Spelling and Grammar", lambda: showing_named(app, "Spelling and Grammar"))
        check("Ctrl+: shows Spelling and Grammar", True)

        # With Check Grammar, the proofreader of Pages '09 that Desk keeps
        # finds a word written twice in the text selected (TXT-11).
        grammar = wait_for(
            "Check Grammar",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.SWITCH
                    and n.get_name() == "Check Grammar"
                    and showing(n)
                ),
                None,
            ),
        )
        if not grammar.get_state_set().contains(Atspi.StateType.CHECKED):
            click_node(grammar, "Letter.odt")
        wait_for(
            "Check Grammar on",
            lambda: grammar.get_state_set().contains(Atspi.StateType.CHECKED),
        )
        # The click gave the switch the keyboard: the document
        # takes it back with a click of its own.
        click_node(document, "Letter.odt")
        wait_for(
            "the document to have the keyboard",
            lambda: document.get_state_set().contains(Atspi.StateType.FOCUSED),
        )
        press("ctrl+End")
        before = text_of(document)
        press("Return")
        type_text("Go to to bed")
        wait_for("the repeated word", lambda: "Go to to bed" in text_of(document))
        press("shift+Home")
        wait_for("the new paragraph selected", lambda: selected() == "Go to to bed")
        find_next = wait_for(
            "the Find Next button",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.PUSH_BUTTON
                    and n.get_name() == "Find Next"
                    and showing(n)
                ),
                None,
            ),
        )
        Atspi.Action.do_action(find_next, 0)
        wait_for("the repeated word found", lambda: selected() == "to to")
        check(
            "the proofreader finds a repeated word (TXT-11)",
            showing_named(app, "Repeated word") is not None,
        )
        # The paragraph goes again, for the checks that follow.
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Letter.odt", "windowfocus", "--sync"],
            check=True,
        )
        press("End", "shift+Home", "BackSpace", "BackSpace")
        wait_for("the paragraph gone", lambda: text_of(document) == before)

        # Ctrl+. shows the emoji and symbols at the cursor (TXT-05).
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Letter.odt", "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+period")
        wait_for(
            "the special characters",
            lambda: any(
                n.get_name() == "Smileys & People" and showing(n) for n in walk(app)
            ),
        )
        check("Ctrl+. shows the special characters (TXT-05)", True)
        press("Escape")

        # Duplicate opens an untitled copy beside the original (DOC-14).
        press("ctrl+shift+d")
        wait_for(
            "the copy",
            lambda: any(
                n.get_role() == Atspi.Role.FRAME and "Letter copy" in (n.get_name() or "")
                for n in walk(app)
            ),
        )
        check("Duplicate opens a copy (DOC-14)", True)

        # Close All saves the documents that have a file, and asks to save
        # each new one with changes, here the copy (DOC-11, DOC-18).
        press("ctrl+alt+w")
        wait_for(
            "the question to save",
            lambda: any(
                n.get_name() == "Save Changes?" and showing(n) for n in walk(app)
            ),
        )
        check("Close All asks to save the changes (DOC-18)", True)
        press("Escape")
    finally:
        writer.terminate()
        writer.wait(timeout=10)
    selections_and_colors(work)
    header_on_the_page(work)
    objects_on_the_page(work)
    text_box_on_the_page(work)
    text_in_a_shape(work)
    object_in_the_text(work)
    shadow_of_a_shape(work)
    shadow_of_the_text(work)
    objects_in_the_outline(work)
    long_documents_stay_quick(work)
    instant_alpha_of_a_picture(work)
    chosen_picture(work)
    chosen_movie(work)
    reduced_movie(work)
    edited_recording(work)
    points_of_a_star(work)
    drawn_with_the_pen(work)
    editable_shape(work)
    connection_line(work)
    position_of_a_turned_shape(work)
    media_browser(work)
    master_objects(work)
    page_layout(work)
    copies_of_a_shape(work)
    objects_between_apps(work)
    styled_text_between_apps(work)
    guide_from_the_ruler(work)
    screen_view(work)
    pages_as_sections(work)
    reflection_of_a_shape(work)
    advanced_gradient(work)
    mask_and_frame(work)
    artistic_line(work)
    shape_library(work)
    mask_from_the_menu(work)
    mask_on_the_page(work)
    adjust_the_image(work)
    images_of_a_gallery(work)
    different_objects(work)
    gnome_window(work)
    two_level_inspector(work)
    sidebar_pages(work)
    add_page_and_new_style(work)
    document_controls(work)
    inventory_commands(work)
    header_and_menus(work)
    format_pane(work)
    object_styles(work)
    text_of_a_shape(work)
    small_screen(work)
    tables_and_charts(work)
    automatic_saving(work)
    mail_merge(work)
    contacts_of_the_desktop(work)
    locked_and_protected(work)
    my_templates(work)
    envelopes(work)
    convert_to_page_layout(work)
    reduce_file_size(work)
    accessibility_pass(work)
    print("All UI tests passed.")


def click(x, y, count=1, control=False):
    """Clicks a point of the screen, holding Ctrl when asked."""
    command = ["xdotool", "mousemove", "--sync", str(int(x)), str(int(y))]
    if control:
        command += ["keydown", "ctrl"]
    command += ["click", "--repeat", str(count), "--delay", "60", "1"]
    if control:
        command += ["keyup", "ctrl"]
    subprocess.run(command, check=True)
    time.sleep(0.4)


def styled(content, style, prop):
    """Whether an automatic text style of content.xml sets a property."""
    found = re.search(
        rf'<style:style style:name="{style}"[^>]*>(.*?)</style:style>', content, re.S
    )
    return found is not None and prop in found.group(1)


def span_style(content, text):
    found = re.search(rf'<text:span text:style-name="([^"]+)">{text}</text:span>', content)
    return found.group(1) if found else None


def selections_and_colors(work):
    """Ctrl and a click add a range to the selection, which formatting
    changes together (TXT-03), and the eyedropper takes a color from the
    screen through the portal (INT-16)."""
    letter = work / "Selections.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    portal = subprocess.Popen(
        [sys.executable, "-I", str(Path(__file__).parent / "helpers" / "fake_portal.py"), "1", "0", "0"],
        stdout=subprocess.PIPE,
        text=True,
    )
    writer = None
    try:
        check("the portal is ready", portal.stdout.readline().strip() == "ready")
        writer = subprocess.Popen([str(WRITER), str(letter)])
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Selections.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Selections.odt", "windowfocus", "--sync"],
            check=True,
        )
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Selections.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        width, height = int(window["WIDTH"]), int(window["HEIGHT"])
        origin = (int(window["X"]), int(window["Y"]))

        def selected():
            if Atspi.Text.get_n_selections(document) == 0:
                caret = caret_of(document)
                return caret, caret
            selection = Atspi.Text.get_selection(document, 0)
            return selection.start_offset, selection.end_offset

        # The words of the line, found by double clicks across the middle
        # of the window, which the page fills.
        line = origin[1] + height // 2
        start = len("US Letter, ")
        first = last = None
        for x in range(origin[0] + 10, origin[0] + width - 10, 8):
            click(x, line, count=2)
            got = selected()
            if got == (0, 2) and first is None:
                first = x
            if got[0] == start and got[1] > start:
                last = x
                break
        check("a double click selects a word", first is not None and last is not None)
        click(first, line, count=2)
        check("a double click selects the first word", selected() == (0, 2))
        click(last, line, count=2, control=True)
        check("Ctrl and a click add the next word", selected() == (start, start + len("landscape")))
        press("ctrl+b")

        # The eyedropper of the text color, in the Colors popover of the
        # Style tab of the Format pane, colors the selection (step 2 of
        # M+); win.colors opens the pane and the popover.
        click(first, line, count=2)
        activate("colors")
        picker = wait_for(
            "the Colors popover",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.PUSH_BUTTON
                    and n.get_name() == "Pick a Color from the Screen"
                    and showing(n)
                ),
                None,
            ),
        )
        check("win.colors opens the Colors popover of the text (INT-16)", showing_named(app, "Blue 3") is not None)
        wait_for("the colors of the document in it (B-019)", lambda: showing_named(app, "Document Color 1"))
        check("it shows the colors the document uses (B-019)", True)
        check(
            "the text color, which is never off, has no None (B-026)",
            popover_button(app, "None") is None,
        )
        Atspi.Action.do_action(picker, 0)
        time.sleep(1)
        press("ctrl+s")

        def saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    content = package.read("content.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return None
            return content if span_style(content, "landscape") else None

        content = wait_for("the saved file", saved)
        us = span_style(content, "US")
        check("both words are bold", us and styled(content, us, 'fo:font-weight="bold"'))
        check(
            "and the second too",
            styled(content, span_style(content, "landscape"), 'fo:font-weight="bold"'),
        )
        check("the word between is not", span_style(content, "Letter,") is None)
        # The first eyedropper of the Style tab is that of the text color.
        check("the eyedropper colors the selection", styled(content, us, '="#ff0000"'))
    finally:
        if writer is not None:
            writer.terminate()
            writer.wait(timeout=10)
        portal.terminate()
        portal.wait(timeout=10)


def header_on_the_page(work):
    """A click above the body puts the cursor in the header, where text is
    typed as in the body, and Esc takes it back (EST-12)."""
    letter = work / "Header.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Header.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Header.odt", "windowfocus", "--sync"],
            check=True,
        )
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Header.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        x = int(window["X"]) + int(window["WIDTH"]) // 2
        middle = int(window["Y"]) + int(window["HEIGHT"]) // 2
        # The line of the letter is in the middle of the window, which the
        # page fills; going up from it, a click comes to the header.
        in_header = False
        for y in range(middle, int(window["Y"]), -8):
            click(x, y)
            if text_of(document) == "\n":
                in_header = True
                break
        check("a click above the body puts the cursor in the header", in_header)
        type_text("Topo")
        wait_for("the text typed in the header", lambda: text_of(document) == "Topo\n")
        press("Escape")
        wait_for("the body again", lambda: text_of(document) == "US Letter, landscape\n")
        press("ctrl+s")

        def saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    styles = package.read("styles.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return None
            return styles if "Topo" in styles else None

        styles = wait_for("the saved file", saved)
        check(
            "the header holds the text typed (EST-12)",
            re.search(r"<style:header>.*Topo.*</style:header>", styles, re.S) is not None,
        )
        # The whole visit is one action of the body.
        press("ctrl+z")
        press("ctrl+s")

        def undone():
            try:
                with zipfile.ZipFile(letter) as package:
                    styles = package.read("styles.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return "Topo" not in styles

        wait_for("the file saved again", undone)
        check("Undo takes back the header as one action", text_of(document) == "US Letter, landscape\n")

        # F9 shows the thumbnails of the pages (INT-19).
        press("F9")
        wait_for(
            "the thumbnail of the first page",
            lambda: any(n.get_name() == "Page 1" and showing(n) for n in walk(app)),
        )
        check("F9 shows the page thumbnails (INT-19)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def points(length):
    """A length of ODF in points."""
    found = re.fullmatch(r"(-?[0-9.]+)(pt|in|cm|mm)", length)
    value, unit = float(found.group(1)), found.group(2)
    return value * {"pt": 1.0, "in": 72.0, "cm": 72 / 2.54, "mm": 72 / 25.4}[unit]


def objects_on_the_page(work):
    """A click selects a shape on the page, which the arrows move and
    Delete removes, with Undo, and typing leaves the text alone while it
    is selected (OBJ-03)."""
    letter = work / "Objects.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    with zipfile.ZipFile(letter) as package:
        files = {name: package.read(name) for name in package.namelist()}
    # A large rectangle in the middle of the page, under the middle of the
    # window.
    files["content.xml"] = with_filled_style(files["content.xml"]).replace(
        b"<office:text>",
        b'<office:text><draw:rect draw:style-name="Filled" text:anchor-type="page" '
        b'text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="120pt" svg:width="600pt" svg:height="400pt"/>',
        1,
    )
    with zipfile.ZipFile(letter, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for name, data in files.items():
            package.writestr(name, data, zipfile.ZIP_DEFLATED)
    writer = subprocess.Popen([str(WRITER), str(letter)])

    def saved_rect(present=True):
        try:
            with zipfile.ZipFile(letter) as package:
                content = package.read("content.xml").decode()
        except (zipfile.BadZipFile, KeyError, OSError):
            return None
        found = re.search(r"<draw:rect [^>]*>", content)
        if present:
            return found.group(0) if found else None
        return found is None

    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Objects.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Objects.odt", "windowfocus", "--sync"],
            check=True,
        )
        # Measured with the Inspector closed: the first document opens
        # with it (B-223).
        show_inspector(app, False)
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Objects.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        click(
            int(window["X"]) + int(window["WIDTH"]) // 2,
            int(window["Y"]) + int(window["HEIGHT"]) // 2,
        )
        type_text("zz")
        time.sleep(0.5)
        check(
            "typing leaves the text alone while a shape is selected (OBJ-21)",
            text_of(document) == "US Letter, landscape\n",
        )
        press("shift+Right", "shift+Down", "ctrl+s")
        rect = wait_for(
            "the moved shape in the saved file",
            lambda: (lambda r: r if r and 'svg:x="96pt"' not in r else None)(saved_rect()),
        )
        x = points(re.search(r'svg:x="([^"]+)"', rect).group(1))
        y = points(re.search(r'svg:y="([^"]+)"', rect).group(1))
        check("Shift and the arrows move the shape by ten points (OBJ-23)", (round(x), round(y)) == (106, 130))
        press("Delete", "ctrl+s")
        wait_for("the file without the shape", lambda: saved_rect(False))
        check("Delete removes the selected shape", True)
        press("ctrl+z", "ctrl+s")
        wait_for("the shape back in the file", saved_rect)
        check("Undo brings it back", True)
        # Alt and an arrow leave a copy a point away, as in Pages (OBJ-22).
        click(
            int(window["X"]) + int(window["WIDTH"]) // 2,
            int(window["Y"]) + int(window["HEIGHT"]) // 2,
        )
        press("alt+Right", "ctrl+s")
        wait_for(
            "the copy in the saved file",
            lambda: saved_content(letter, r"(?s)<draw:rect .*<draw:rect "),
        )
        check("Alt and an arrow copy the shape (OBJ-22)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def text_box_on_the_page(work):
    """A double click on a text box puts the cursor in its text, where
    typing goes, and Esc takes it back to the body (OBJ-13)."""
    letter = work / "Box.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    with zipfile.ZipFile(letter) as package:
        files = {name: package.read(name) for name in package.namelist()}
    files["content.xml"] = files["content.xml"].replace(
        b"<office:text>",
        b'<office:text><draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="120pt" svg:width="600pt" svg:height="400pt">'
        b"<draw:text-box><text:p>Caixa</text:p></draw:text-box></draw:frame>",
        1,
    )
    with zipfile.ZipFile(letter, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for name, data in files.items():
            package.writestr(name, data, zipfile.ZIP_DEFLATED)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Box.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Box.odt", "windowfocus", "--sync"],
            check=True,
        )
        # Measured with the Inspector closed: the first document opens
        # with it (B-223).
        show_inspector(app, False)
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Box.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        click(
            int(window["X"]) + int(window["WIDTH"]) // 2,
            int(window["Y"]) + int(window["HEIGHT"]) // 2,
            count=2,
        )
        wait_for("the text of the box", lambda: text_of(document) == "Caixa\n")
        check("a double click on a text box edits its text (OBJ-13)", True)
        press("ctrl+End")
        type_text(" nova")
        wait_for("the typed text in the box", lambda: text_of(document) == "Caixa nova\n")
        press("Escape")
        wait_for("the body again", lambda: text_of(document) == "US Letter, landscape\n")
        press("ctrl+s")

        def saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    content = package.read("content.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return re.search(r"<draw:text-box[^>]*>.*Caixa nova.*</draw:text-box>", content, re.S)

        wait_for("the saved text box", saved)
        check("the text typed in the box is saved in it", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def text_in_a_shape(work):
    """A double click on a shape puts the cursor in it, and what is typed
    is kept as the text of the shape (OBJ-08)."""
    letter = work / "Shape.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    with zipfile.ZipFile(letter) as package:
        files = {name: package.read(name) for name in package.namelist()}
    files["content.xml"] = with_filled_style(files["content.xml"]).replace(
        b"<office:text>",
        b'<office:text><draw:rect draw:style-name="Filled" text:anchor-type="page" '
        b'text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="120pt" svg:width="600pt" svg:height="400pt"/>',
        1,
    )
    with zipfile.ZipFile(letter, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for name, data in files.items():
            package.writestr(name, data, zipfile.ZIP_DEFLATED)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Shape.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Shape.odt", "windowfocus", "--sync"],
            check=True,
        )
        # Measured with the Inspector closed: the first document opens
        # with it (B-223).
        show_inspector(app, False)
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Shape.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        click(
            int(window["X"]) + int(window["WIDTH"]) // 2,
            int(window["Y"]) + int(window["HEIGHT"]) // 2,
            count=2,
        )
        wait_for("the empty text of the shape", lambda: text_of(document) == "\n")
        check("a double click on a shape edits its text (OBJ-08)", True)
        type_text("Forma")
        wait_for("the typed text in the shape", lambda: text_of(document) == "Forma\n")
        press("Escape")
        wait_for("the body again", lambda: text_of(document) == "US Letter, landscape\n")
        press("ctrl+s")

        def saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    content = package.read("content.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return re.search(r"<draw:rect[^>]*>.*Forma.*</draw:rect>", content, re.S)

        wait_for("the saved shape", saved)
        check("the text typed in the shape is saved in it", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


SHAPE = (
    b'<draw:rect draw:style-name="Filled" text:anchor-type="page" text:anchor-page-number="1" '
    b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt"/>'
)

# The blue that shapes are inserted with. A shape with no fill is selected
# only on its outline, as in Pages (OBJ-21).
FILLED = (
    b'<style:style style:name="Filled" style:family="graphic">'
    b'<style:graphic-properties draw:fill="solid" draw:fill-color="#6c9fd8"/></style:style>'
)


def with_filled_style(content):
    """The content of a document with the style of filled shapes."""
    if b"<office:automatic-styles/>" in content:
        return content.replace(
            b"<office:automatic-styles/>",
            b"<office:automatic-styles>" + FILLED + b"</office:automatic-styles>",
            1,
        )
    return content.replace(b"<office:automatic-styles>", b"<office:automatic-styles>" + FILLED, 1)


def png(width, height, rgb):
    """A PNG of one color."""
    import struct
    import zlib

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    rows = b"".join(b"\0" + bytes(rgb) * width for _ in range(height))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows))
        + chunk(b"IEND", b"")
    )


def open_with_a_shape(work, name, shape=SHAPE, extra=None):
    """Opens a copy of the fixture with a shape over its text, shows the
    Inspector and selects the shape; returns the process, the app on the
    accessibility bus and the file. `extra` adds files to the package."""
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    with zipfile.ZipFile(letter) as package:
        files = {n: package.read(n) for n in package.namelist()}
    files["content.xml"] = with_filled_style(files["content.xml"]).replace(
        b"<office:text>", b"<office:text>" + shape, 1
    )
    files.update(extra or {})
    with zipfile.ZipFile(letter, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for n, data in files.items():
            package.writestr(n, data, zipfile.ZIP_DEFLATED)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, name),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        geometry = subprocess.run(
            ["xdotool", "search", "--name", name, "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        show_inspector(app, True)
        click(
            int(window["X"]) + int(window["WIDTH"]) // 3,
            int(window["Y"]) + int(window["HEIGHT"]) * 3 // 4,
        )
    except BaseException:
        writer.terminate()
        writer.wait(timeout=10)
        raise
    return writer, app, letter


def toggle_switch_row(app, title, what):
    """Turns the switch of the first showing row titled `title`."""
    def has_switch(node):
        return any(n.get_role() in SWITCHES and n.get_n_actions() for n in walk(node))

    switch = wait_for(what, lambda: inspector_node(app, title, has_switch))
    toggle = next(n for n in walk(switch) if n.get_role() in SWITCHES and n.get_n_actions())
    Atspi.Action.do_action(toggle, 0)


def saved_content(letter, pattern):
    try:
        with zipfile.ZipFile(letter) as package:
            content = package.read("content.xml").decode()
    except (zipfile.BadZipFile, KeyError, OSError):
        return False
    return re.search(pattern, content)


def object_in_the_text(work):
    """The Inspector puts a selected shape in the line of the text, and it
    is saved there (OBJ-01)."""
    writer, app, letter = open_with_a_shape(work, "Inline.odt")
    try:
        toggle_switch_row(app, "Inline with Text", "the Wrap group of the Inspector")
        check("a selected shape shows whether it is in the text", True)
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved shape in the text",
            lambda: saved_content(letter, r"<text:p[^>]*>[^<]*<draw:rect[^>]*as-char"),
        )
        check("the shape put in the text is saved in the line (OBJ-01)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def shadow_of_a_shape(work):
    """The Graphic group of the Inspector gives a selected shape a shadow,
    which is saved with it (OBJ-11)."""
    writer, app, letter = open_with_a_shape(work, "Shadow.odt")
    try:
        toggle_switch_row(app, "Shadow", "the Graphic group of the Inspector")
        check("a selected shape shows whether it has a shadow", True)
        wait_for(
            "the rows of the shadow",
            lambda: (lambda n: n if showing(n) else None)(find_named(app, "Shadow Blur")),
        )
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved shadow",
            lambda: saved_content(letter, r'draw:shadow="visible"'),
        )
        check("the shadow of the shape is saved (OBJ-11)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def shadow_of_the_text(work):
    """The Inspector gives the selected text a shadow, as the Graphic
    inspector of Pages does when text is selected, and it is saved with
    it (FMT-03)."""
    writer, app, letter = open_with_a_shape(work, "TextShadow.odt")
    try:
        press("Escape")
        press("ctrl+a")
        def switch():
            return inspector_node(
                app,
                "Text Shadow",
                lambda n: n.get_role() != Atspi.Role.LABEL and Atspi.Action.get_n_actions(n) > 0,
            )

        Atspi.Action.do_action(wait_for("the Text Shadow switch of the Inspector", switch), 0)
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved shadow of the text",
            lambda: saved_content(letter, r'fo:text-shadow="[^"n]'),
        )
        check("the Inspector gives the text a shadow, which is saved (FMT-03)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def objects_in_the_outline(work):
    """The outline shows the objects of a paragraph in miniature when asked
    (TXT-14)."""
    inline = (
        b'<text:p>A shape <draw:rect text:anchor-type="as-char" '
        b'svg:width="40pt" svg:height="20pt"/> in the line</text:p>'
    )
    writer, app, letter = open_with_a_shape(work, "Outline.odt", inline)
    try:
        activate("outline")
        button = wait_for(
            "the button that shows objects in miniature",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_name() == "Show Objects in Miniature" and showing(n)
                ),
                None,
            ),
        )
        check("the outline shows its bar (TXT-14)", True)
        Atspi.Action.do_action(button, 0)
        wait_for(
            "the objects of the paragraph in miniature",
            lambda: next(
                (n for n in walk(app) if n.get_name() == "Objects" and showing(n)),
                None,
            ),
        )
        check("the outline shows the objects of a paragraph in miniature (TXT-14)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def long_documents_stay_quick(work):
    """A document of 9000 paragraphs and about 300 pages: the outline
    makes the rows in view first and the rest while the window is idle,
    and the thumbnails draw the pages in view first, so the window keeps
    answering while they show (B-059). The longest wait for an answer of
    the window over a few seconds is timed, as the state of an action
    asked again and again."""
    words = b"Words that fill the line of a long document, paragraph "
    paragraphs = b"".join(
        (b'<text:h text:outline-level="1">Topic %d</text:h>' % n)
        if n % 30 == 0
        else (b"<text:p>" + words + b"%d</text:p>" % n)
        for n in range(9000)
    )
    writer, app, letter = open_with_a_shape(work, "Long.odt", paragraphs)

    def longest_wait(seconds=6):
        longest = 0.0
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            started = time.monotonic()
            action_state("thumbnails")
            longest = max(longest, time.monotonic() - started)
            time.sleep(0.05)
        return longest

    try:
        started = time.monotonic()
        activate("outline")
        wait = max(time.monotonic() - started, longest_wait())
        print(f"the outline of 9000 paragraphs: the window waited at most {wait:.2f} s")
        check("the window answers while the outline of 9000 paragraphs is made (B-059)", wait < 1)
        activate("outline")
        activate("thumbnails")
        wait_for("the thumbnail of the first page", lambda: showing_named(app, "Page 1"))
        longest_wait(3)
        # Typing lays out again only the paragraph typed in, and draws
        # again only the page it is on: before, three keys held the window
        # for 7.6 s in a debug build, as long as 1.1 s now with the
        # dictionary read at the first key.
        press("Escape", "ctrl+Home")
        type_text("abc")
        wait = longest_wait(4)
        print(f"typing with the thumbnails of 300 pages: the window waited at most {wait:.2f} s")
        check("and while typing beside the thumbnails of 300 pages (B-059)", wait < 3)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def instant_alpha_of_a_picture(work):
    """Instant Alpha takes out the color clicked in a selected picture,
    and the click is saved with it (OBJ-06)."""
    picture = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/gray.png" xlink:type="simple"/></draw:frame>'
    )
    writer, app, letter = open_with_a_shape(
        work,
        "Alpha.odt",
        picture,
        {"Pictures/gray.png": png(16, 16, (128, 128, 128))},
    )
    try:
        button = wait_for(
            "the Image group of the Inspector",
            lambda: inspector_node(app, "Take Out a Color"),
        )
        check("a selected picture offers Instant Alpha", True)
        reveal(button, "Alpha.odt")
        click_node(button, "Alpha.odt")
        time.sleep(0.5)
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Alpha.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        click(
            int(window["X"]) + int(window["WIDTH"]) // 3,
            int(window["Y"]) + int(window["HEIGHT"]) * 3 // 4,
        )
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved click of Instant Alpha",
            lambda: saved_content(letter, r'desk:instant-alpha="\d+ \d+ 20"'),
        )
        check("the color clicked in the picture is taken out and saved (OBJ-06)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


CHOOSE = "Choose an Image, Movie, Sound or 3D Object"


def choose_file(app, path):
    """Asks Insert, Choose… for a file and picks it in the dialog."""
    press("Escape", "ctrl+alt+p")
    pick(app, CHOOSE, "Open", path)


def pick(app, title, accept, path):
    """Picks `path` in the file dialog of GTK called `title`, whose button
    is called `accept`."""
    wait_for(
        f"the dialog {title}",
        lambda: next(
            (n for n in walk(app) if n.get_name() == title and showing(n)),
            None,
        ),
    )

    def location():
        # The entry of the dialog that takes a path, once it has the
        # keyboard.
        try:
            return next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.TEXT
                    and n.get_state_set().contains(Atspi.StateType.EDITABLE)
                    and n.get_state_set().contains(Atspi.StateType.FOCUSED)
                    and showing(n)
                ),
                None,
            )
        except GLib.GError:
            return None

    # The dialog takes the keyboard from the display, which has no window
    # manager to give it.
    subprocess.run(
        ["xdotool", "search", "--sync", "--name", title, "windowfocus", "--sync"],
        check=True,
    )
    press("ctrl+l")
    entry = wait_for("the location entry of the dialog", location)
    Atspi.EditableText.set_text_contents(entry, str(path))
    wait_for("the path in the dialog", lambda: text_of(entry) == str(path))

    def open_button():
        # The button of the dialog, and not of the window; Return would search
        # the recent files when the dialog shows them.
        try:
            for n in walk(app):
                if n.get_role() == Atspi.Role.PUSH_BUTTON and n.get_name() == accept:
                    up = n.get_parent()
                    while up is not None and up.get_name() != title:
                        up = up.get_parent()
                    if up is not None:
                        return n
        except GLib.GError:
            pass
        return None

    def opened():
        # On a slow machine the dialog can still be checking the path it
        # was given, and then it lets a click on it go; a person would
        # click again, and so does the test until the dialog closes.
        try:
            if not any(n.get_name() == title and showing(n) for n in walk(app)):
                return True
        except GLib.GError:
            return False
        button = open_button()
        if button is not None:
            button.do_action(0)
        time.sleep(1)
        return False

    wait_for(f"the {accept} button of the dialog", open_button)
    wait_for("the dialog to take the path", opened)


def showing_named(app, name):
    """The node of a name that shows, if there is one."""
    try:
        return next((n for n in walk(app) if n.get_name() == name and showing(n)), None)
    except GLib.GError:
        # A part of a dialog that closed while it was walked.
        return None


# The roles of switches: AT-SPI 2.52 has its own.
SWITCHES = {Atspi.Role.CHECK_BOX, getattr(Atspi.Role, "SWITCH", Atspi.Role.CHECK_BOX)}

# The levels of the Inspector, and the tabs under them, by the names of
# their toggles (INT-13).
LEVELS = ("Format", "Document")
TABS = ("Style", "Layout", "More", "Image", "Text", "Movie", "Sound", "Arrange", "Document",
        "Section", "Info", "Table", "Cell", "Chart", "Axis", "Series", "Wedges",
        "Equation")


def show_inspector(app, on):
    """Shows or hides the Inspector with its key, Ctrl+Alt+I, when it is
    not so: the first document of a window opens with it (B-223)."""
    def shows():
        return bool(toggles_named(app, ("Format",)))

    if shows() != on:
        press("ctrl+alt+i")
        wait_for("the Inspector to show" if on else "the Inspector to hide", lambda: shows() == on)


def toggles_named(app, names, role=Atspi.Role.RADIO_BUTTON):
    """The showing toggles of the Inspector named one of `names`: the
    levels are radio buttons, and the tabs page tabs."""
    try:
        return [
            n
            for n in walk(app)
            if n.get_role() == role and n.get_name() in names and showing(n)
        ]
    except GLib.GError:
        return []


def tab_toggles(app):
    """The showing toggles of the tabs of the Inspector."""
    return toggles_named(app, TABS, Atspi.Role.PAGE_TAB)


def popover_button(app, name):
    """The showing push button of a name, such as one of a popover."""
    try:
        return next(
            (
                n
                for n in walk(app)
                if n.get_name() == name
                and n.get_role() == Atspi.Role.PUSH_BUTTON
                and showing(n)
            ),
            None,
        )
    except GLib.GError:
        return None


def checked(node):
    """Whether a switch or a toggle is on."""
    return node.get_state_set().contains(Atspi.StateType.CHECKED)


def has_action(node):
    """Whether a node can be clicked through the accessibility tree."""
    try:
        return Atspi.Action.get_n_actions(node) > 0
    except (GLib.GError, TypeError, NotImplementedError):
        return False


def inspector_node(app, name, accept=None):
    """The showing node of a name in the Inspector, going through its
    levels and their tabs until one shows it. `accept` narrows the
    nodes."""
    def look():
        try:
            return next(
                (
                    n
                    for n in walk(app)
                    if n.get_name() == name and showing(n) and (accept is None or accept(n))
                ),
                None,
            )
        except GLib.GError:
            return None

    found = look()
    if found is not None:
        return found
    for level in LEVELS:
        try:
            for toggle in toggles_named(app, (level,))[:1]:
                Atspi.Action.do_action(toggle, 0)
            time.sleep(0.3)
            found = look()
            if found is not None:
                return found
            for toggle in tab_toggles(app):
                Atspi.Action.do_action(toggle, 0)
                time.sleep(0.3)
                found = look()
                if found is not None:
                    return found
        except GLib.GError:
            # The Inspector made its tabs again for a new selection; the
            # next look finds the new toggles.
            return None
    return None


def tab_shown(app, tab, name):
    """Opens a tab of the Inspector by its name, as Show in Inspector
    does, and returns the showing node named `name` in it (INT-13)."""
    activate("inspector-tab", tab)
    time.sleep(0.3)
    return showing_named(app, name)


def link_node(app, name):
    """The showing node of a name in the Link popover, which the Link row
    of the More tab of text opens (INT-13)."""
    found = showing_named(app, name)
    if found is not None:
        return found
    button = inspector_node(app, "Link", lambda n: n.get_role() == Atspi.Role.TOGGLE_BUTTON)
    if button is not None:
        Atspi.Action.do_action(button, 0)
        time.sleep(0.5)
    return showing_named(app, name)


def opened_without_portals(work, name):
    """Opens a document with a shape, with the file dialog of GTK, which is
    on the accessibility bus with the app, and not the one of a portal."""
    os.environ["GDK_DEBUG"] = "no-portals"
    try:
        return open_with_a_shape(work, name)
    finally:
        del os.environ["GDK_DEBUG"]


def chosen_picture(work):
    """Insert, Choose… puts a photograph on the page, and it is saved as
    the JPEG it came as (OBJ-01)."""
    photo = work / "photo.jpg"
    photo.write_bytes((ROOT / "crates" / "desk-render" / "tests" / "two-colors.jpg").read_bytes())
    writer, app, letter = opened_without_portals(work, "Photo.odt")
    try:
        choose_file(app, photo)
        check("Insert, Choose… asks for an image", True)
        wait_for("the Image group of the Inspector", lambda: inspector_node(app, "Take Out a Color"))
        check("the chosen picture is on the page and selected", True)
        wait_for("the name in the File row", lambda: showing_named(app, "photo.jpg"))
        check("the Image tab names the file (B-124)", True)
        press("ctrl+s")
        wait_for(
            "the saved photograph",
            lambda: saved_content(letter, r'xlink:href="Pictures/object\d+\.jpg"'),
        )
        with zipfile.ZipFile(letter) as package:
            name = next(n for n in package.namelist() if n.endswith(".jpg"))
            check("the photograph is saved as it came", package.read(name) == photo.read_bytes())
        check("its name is saved with it (B-124)", saved_content(letter, 'desk:file-name="photo.jpg"'))
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def chosen_movie(work):
    """Insert, Choose… puts a movie on the page with its first frame as its
    poster, and it is saved with it (OBJ-18, OBJ-19)."""
    movie = work / "movie.mp4"
    movie.write_bytes((ROOT / "tests" / "ui" / "fixtures" / "movie.mp4").read_bytes())
    writer, app, letter = opened_without_portals(work, "Movie.odt")
    try:
        choose_file(app, movie)
        wait_for("the Movie tab of the Inspector", lambda: tab_shown(app, "movie", "Edit Movie"))
        check("the chosen movie is on the page and selected (OBJ-18)", True)
        wait_for("the name in the File row", lambda: showing_named(app, "movie.mp4"))
        check("the Movie tab names the file (B-124)", True)
        wait_for("the styles of a movie", lambda: tab_shown(app, "style", "Object Styles"))
        check("the Style tab of a movie has the movie styles (B-126)", True)
        wait_for("the Movie tab again", lambda: tab_shown(app, "movie", "Edit Movie"))
        press("ctrl+s")
        wait_for(
            "the saved movie",
            lambda: saved_content(letter, r'<draw:plugin xlink:href="Media/object\d+\.mp4"'),
        )
        with zipfile.ZipFile(letter) as package:
            name = next(n for n in package.namelist() if n.endswith(".mp4"))
            check("the movie is saved as it came", package.read(name) == movie.read_bytes())
        check(
            "its first frame is saved as its poster (OBJ-19)",
            saved_content(letter, r'</draw:plugin><draw:image xlink:href="Pictures/object\d+\.png"'),
        )
        # It lasts a second: it repeats, to be seen playing.
        choose_in_list(app, "Repeat", "Movie.odt", ["Down", "Return"])
        play = wait_for("the Play button of the Inspector", lambda: tab_shown(app, "movie", "Play"))
        play.do_action(0)
        wait_for("the Pause button of the Inspector", lambda: showing_named(app, "Pause"))
        check(
            "the movie plays in its place, and not in a window (OBJ-19)",
            not toggles_named(app, ("Movie",), Atspi.Role.FRAME),
        )
        showing_named(app, "Pause").do_action(0)
        wait_for("the Play button again", lambda: showing_named(app, "Play"))
        check("the Inspector plays the movie and pauses it (OBJ-19)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def reduced_movie(work):
    """Reduce Media takes out of a movie what comes after its stop, and the
    smaller movie is saved (OBJ-20)."""
    movie = work / "movie.mp4"
    movie.write_bytes((ROOT / "tests" / "ui" / "fixtures" / "movie.mp4").read_bytes())
    writer, app, letter = opened_without_portals(work, "Reduced.odt")
    try:
        choose_file(app, movie)
        edit = wait_for("Edit Movie in the Inspector", lambda: tab_shown(app, "movie", "Edit Movie"))
        reveal(edit, "Reduced.odt")
        click_node(edit, "Reduced.odt")
        stop = wait_for(
            "the field of Stop in Edit Movie",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_name() == "Stop" and n.get_role() == Atspi.Role.TEXT and showing(n)
                ),
                None,
            ),
        )
        reveal(stop, "Reduced.odt")
        # The extents count from inside the borders of the window, and the
        # field is only as high as its text.
        box, (left, top) = extents(stop), window_origin("Reduced.odt")
        click(left + box.x + box.width // 2, top + box.y + box.height // 2 + 10)
        press("ctrl+a")
        press("ctrl+x")
        wait_for("the time to be cut", lambda: Atspi.Text.get_text(stop, 0, -1) == "")
        check("Select All and Cut in a field leave the movie alone (B-124)", showing_named(app, "Edit Movie"))
        type_text("0:00.5")
        press("Return")
        wait_for(
            "the time that was typed, as the field says times",
            lambda: Atspi.Text.get_text(stop, 0, -1) == "00:00:00.500",
        )
        check("a time typed in Stop trims the movie (B-124)", True)
        reduce = wait_for("the Reduce Media row", lambda: showing_named(app, "Reduce Media"))
        reveal(reduce, "Reduced.odt")
        click_node(reduce, "Reduced.odt")
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved movie",
            lambda: saved_content(letter, r'<draw:plugin xlink:href="Media/object\d+\.mp4"'),
        )
        with zipfile.ZipFile(letter) as package:
            name = next(n for n in package.namelist() if n.endswith(".mp4"))
            saved = package.read(name)
        check(
            "the reduced movie is saved smaller (OBJ-20)",
            0 < len(saved) < len(movie.read_bytes()) and saved[4:8] == b"ftyp",
        )
        kept_choices(app)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def kept_choices(app):
    """Reduce File Size opens with the choices of the last time that it
    reduced a file, and not with those of a window cancelled (B-124-media
    AC-24)."""

    def images():
        return showing_named(app, "Reduce Large Images")

    for button, before in (("Cancel", True), ("Reduce This File", True), ("Cancel", False)):
        activate("reduce-file-size")
        row = wait_for("Reduce Large Images", images)
        check(f"Reduce Large Images is {'on' if before else 'off'} (B-268)", checked(row) == before)
        if before:
            press("alt+i")
            wait_for("Reduce Large Images turned off", lambda: not checked(images()))
        showing_named(app, button).do_action(0)
        wait_for("the window to close", lambda: images() is None)


def media_browser(work):
    """The Media Browser, in the popover of Media, shows the photographs of
    the Pictures folder, and one activated there goes on the page (INT-14)."""
    pictures = work / "Pictures"
    pictures.mkdir(exist_ok=True)
    photo = pictures / "browsed.jpg"
    photo.write_bytes((ROOT / "crates" / "desk-render" / "tests" / "two-colors.jpg").read_bytes())
    dirs = Path(os.environ["XDG_CONFIG_HOME"]) / "user-dirs.dirs"
    dirs.write_text(f'XDG_PICTURES_DIR="{pictures}"\n')
    writer, app, letter = open_with_a_shape(work, "Browsed.odt")
    try:
        press("Escape")
        # The folders are read when the browser first shows.
        activate("media-browser")
        cell = wait_for("the photograph in the Media Browser", lambda: showing_named(app, "browsed.jpg"))
        check("the Media Browser shows the Pictures folder (INT-14)", True)
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Browsed.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        box = Atspi.Component.get_extents(cell, Atspi.CoordType.WINDOW)
        # A double click activates it, as in the browser of Pages.
        click(int(window["X"]) + box.x + box.width / 2, int(window["Y"]) + box.y + box.height / 2, 2)
        wait_for("the popover of Media to close", lambda: showing_named(app, "Choose File…") is None)
        check("the popover of Media closes as the photograph goes on the page (INT-14)", True)
        # The Inspector stays at the side, and shows the photograph.
        wait_for("the Image group of the Inspector", lambda: inspector_node(app, "Take Out a Color"))
        check("an activated photograph goes on the page (INT-14)", True)
    finally:
        dirs.unlink(missing_ok=True)
        writer.terminate()
        writer.wait(timeout=10)


def points_of_a_star(work):
    """The Shape group of the Inspector sets the points of a selected
    star, which are saved with it (OBJ-11)."""
    star = (
        b'<draw:custom-shape draw:style-name="Filled" text:anchor-type="page" '
        b'text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:enhanced-geometry draw:type="star5"/></draw:custom-shape>'
    )
    writer, app, letter = open_with_a_shape(work, "Star.odt", star)
    try:
        row = wait_for(
            "the Shape group of the Inspector",
            lambda: inspector_node(
                app,
                "Star Points",
                lambda n: any(c.get_role() == Atspi.Role.SPIN_BUTTON for c in walk(n)),
            ),
        )
        check("a selected star shows its points", True)
        spin = next(node for node in walk(row) if node.get_role() == Atspi.Role.SPIN_BUTTON)
        Atspi.Value.set_current_value(spin, 7.0)
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved points of the star",
            lambda: saved_content(letter, r'desk:shape="star 7 3820"'),
        )
        check("the points of the star are saved (OBJ-11)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def recording(seconds):
    """A sound as Record Audio writes one: a WAVE file that says what made
    it. The machine of the tests has no microphone."""
    chunks = [
        (b"fmt ", struct.pack("<HHIIHH", 1, 1, 44_100, 88_200, 2, 16)),
        (b"LIST", b"INFOISFT" + struct.pack("<I", 18) + b"Desk Record Audio\0"),
        (b"data", struct.pack("<h", 9_000) * 44_100 * seconds),
    ]
    body = b"WAVE" + b"".join(id_ + struct.pack("<I", len(data)) + data for id_, data in chunks)
    return b"RIFF" + struct.pack("<I", len(body)) + body


def edited_recording(work):
    """Edit Recording trims a recording with the handles of its waveform,
    which the keys move, and the shorter sound is saved (W118, AC-18,
    AC-20, AC-21)."""
    sound = work / "greeting.wav"
    sound.write_bytes(recording(3))
    writer, app, letter = opened_without_portals(work, "Recording.odt")

    def handle(name):
        named = (n for n in walk(app) if n.get_name() == name and n.get_role() == Atspi.Role.SLIDER)
        return next(filter(showing, named), None)

    def sensitive(button):
        return button.get_state_set().contains(Atspi.StateType.SENSITIVE)

    try:
        choose_file(app, sound)
        edit = wait_for("Edit Recording", lambda: tab_shown(app, "movie", "Edit Recording"))
        reveal(edit, "Recording.odt")
        click_node(edit, "Recording.odt")
        start = wait_for("the handle of the start", lambda: handle("Start"))
        trim = showing_named(app, "Trim")
        check("Trim waits for a part to be chosen", not sensitive(trim))
        # The handle is narrow, and the extents count from inside the borders
        # of the window.
        box, (left, top) = extents(start), window_origin("Recording.odt")
        click(left + box.x + box.width // 2 + 10, top + box.y + box.height // 2 + 10)
        press("Page_Up")
        wait_for("Trim, once a part is chosen", lambda: sensitive(trim))
        value = Atspi.Value.get_current_value(handle("Start"))
        check("the keys move the handle by a second", abs(value - 1) < 0.2)
        trim.do_action(0)
        wait_for("the whole recording again", lambda: not sensitive(trim))
        showing_named(app, "Done").do_action(0)
        wait_for("the window to close", lambda: handle("Start") is None)
        press("ctrl+s")
        wait_for(
            "the saved recording",
            lambda: saved_content(letter, r'<draw:plugin xlink:href="Media/object\d+\.wav"'),
        )
        with zipfile.ZipFile(letter) as package:
            saved = package.read(next(n for n in package.namelist() if n.endswith(".wav")))
        length = len(saved) / 88_200
        check(f"the saved recording is shorter ({length:.1f} s)", 1.7 < length < 2.2)
        check("it can be edited again", b"Desk Record Audio" in saved)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def activate(action, value=None):
    """Activates an action of the first window of Desk Writer, as its menu
    item does, through the actions that GTK puts on the session bus: the
    items of GTK's menus have no names for the accessibility tree. A value
    is the string that the item gives the action."""
    if value is None:
        parameter = "[]"
    elif isinstance(value, bool):
        parameter = f"[<{str(value).lower()}>]"
    elif isinstance(value, int):
        parameter = f"[<{value}>]"
    else:
        parameter = f"[<'{value}'>]"
    subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Writer",
            "--object-path", "/br/com/brahm/Desk/Writer/window/1",
            "--method", "org.gtk.Actions.Activate", action, parameter, "{}",
        ],
        check=True,
        capture_output=True,
    )


def drawn_with_the_pen(work):
    """The pen draws a shape point by point, and a click on its first
    point closes it (OBJ-09)."""
    writer, app, letter = open_with_a_shape(work, "Pen.odt")
    try:
        press("Escape")
        press("ctrl+shift+alt+p")
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Pen.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        x, y = int(window["X"]), int(window["Y"])
        w, h = int(window["WIDTH"]), int(window["HEIGHT"])
        corners = [(w // 4, h // 3), (w // 2, h // 4), (w // 2, h // 2)]
        for cx, cy in corners + corners[:1]:
            click(x + cx, y + cy)
            time.sleep(0.4)
        press("ctrl+s")
        wait_for(
            "the saved shape drawn with the pen",
            lambda: saved_content(letter, r'desk:shape="path closed"'),
        )
        check("the pen draws a shape that a click on its first point closes (OBJ-09)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def editable_shape(work):
    """Make Editable turns a selected rectangle into a shape of points,
    and Smooth Path turns its corners into curves (OBJ-10)."""
    writer, app, letter = open_with_a_shape(work, "Editable.odt")
    try:
        wait_for(
            "the Metrics group of the Inspector",
            lambda: inspector_node(app, "Width"),
        )
        activate("make-editable")
        time.sleep(0.5)
        press("ctrl+s")
        wait_for(
            "the saved editable shape",
            lambda: saved_content(letter, r'desk:shape="path closed"'),
        )
        check("Make Editable turns the rectangle into points (OBJ-10)", True)
        activate("smooth-path")
        time.sleep(0.5)
        press("ctrl+s")
        wait_for(
            "the saved smooth shape",
            lambda: saved_content(letter, r'draw:enhanced-path="M [-\d]+ [-\d]+ C '),
        )
        check("Smooth Path turns its corners into curves (OBJ-10)", True)
        activate("sharpen-path")
        # Tab goes to the first point, which Split Path cuts the path at.
        press("Tab")
        wait_for("a selected point", lambda: action_enabled("split-path"))
        activate("split-path")
        press("ctrl+s")
        wait_for(
            "the saved open path",
            lambda: saved_content(letter, r'desk:shape="path open"'),
        )
        check("Split Path opens the path at the selected point (W114)", True)
        activate("close-path")
        press("ctrl+s")
        wait_for(
            "the saved closed path",
            lambda: saved_content(letter, r'desk:shape="path closed"'),
        )
        check("Close Path closes it (W114)", True)
        done = wait_for("the bar of the points", lambda: showing_named(app, "Done"))
        done.get_action_iface().do_action(0)
        wait_for("the bar to close", lambda: not showing_named(app, "Done"))
        check("Done ends the editing of the points (W114)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def connection_line(work):
    """A connection line follows the shape it joins when the shape moves,
    and is saved joined to it; a new one with corners becomes a curve
    (OBJ-31)."""
    joined = SHAPE.replace(b"<draw:rect ", b'<draw:rect draw:id="a" ', 1) + (
        b'<draw:rect draw:id="b" draw:style-name="Filled" text:anchor-type="page" '
        b'text:anchor-page-number="1" '
        b'svg:x="450pt" svg:y="250pt" svg:width="100pt" svg:height="100pt"/>'
        b'<draw:connector text:anchor-type="page" text:anchor-page-number="1" '
        b'draw:start-shape="a" draw:end-shape="b" '
        b'svg:x1="396pt" svg:y1="300pt" svg:x2="450pt" svg:y2="300pt"/>'
    )
    writer, app, letter = open_with_a_shape(work, "Connection.odt", shape=joined)
    try:
        wait_for(
            "the Metrics group of the Inspector",
            lambda: inspector_node(app, "Width"),
        )
        # Ten points left, and the line's start with it.
        press("shift+Left")
        time.sleep(0.5)
        press("ctrl+s")

        def start():
            match = saved_content(
                letter, r'<draw:connector[^>]*draw:start-shape="[^"]+"[^>]*svg:x1="([\d.]+)pt"'
            ) or saved_content(
                letter, r'<draw:connector[^>]*svg:x1="([\d.]+)pt"[^>]*draw:start-shape="[^"]+"'
            )
            return match and float(match.group(1)) < 390

        wait_for("the saved connection line, moved with its shape", start)
        check("a connection line follows the shape it joins (OBJ-31)", True)

        activate("insert-corner-connection")
        spin_of(app, "End Offset")
        check("the Arrange tab has the offsets of a new line (B-124 AC-3)", True)
        press("ctrl+s")
        kind = r'<draw:connector[^>]*draw:type="%s"'
        wait_for("the saved line with corners", lambda: saved_content(letter, kind % "standard"))
        activate("change-line-type")
        press("ctrl+s")
        wait_for("the saved curve", lambda: saved_content(letter, kind % "curve"))
        check("Change Line Type makes a curve of a line with corners (OBJ-31)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def spin_of(app, title):
    """The spin button of the showing row titled `title`."""
    def has_spin(node):
        return any(n.get_role() == Atspi.Role.SPIN_BUTTON for n in walk(node))

    def the_row():
        # A row of Libadwaita is named by its title and its unit.
        return next(
            (n for n in walk(app) if n.get_role() == Atspi.Role.SPIN_BUTTON
             and n.get_name().startswith(title + " ") and showing(n)),
            None,
        ) or inspector_node(app, title, has_spin)

    row = wait_for(f"the {title} row of the Inspector", the_row)
    return next(node for node in walk(row) if node.get_role() == Atspi.Role.SPIN_BUTTON)


def position_of_a_turned_shape(work):
    """X and Y of the Metrics place the box that holds a turned shape
    (OBJ-29)."""
    writer, app, letter = open_with_a_shape(work, "Turned.odt")
    try:
        x = spin_of(app, "X")
        # The shape is 300 by 200 points, at 96 points from the left, shown
        # in the units of the preferences.
        per_point = Atspi.Value.get_current_value(x) / 96
        Atspi.Value.set_current_value(spin_of(app, "Rotate"), 90)
        # A quarter turn about its middle: the box that holds it is 200
        # points wide, 50 points further right.
        wait_for(
            "X of the turned shape",
            lambda: abs(Atspi.Value.get_current_value(x) / per_point - 146) < 0.5 or None,
        )
        check("X of a turned shape is where the box that holds it starts (OBJ-29)", True)
        Atspi.Value.set_current_value(x, 100 * per_point)
        time.sleep(0.5)
        press("ctrl+s")

        def moved():
            # ODF places the turned corner of the frame, here the bottom
            # left, which a quarter turn takes to the left of the box.
            found = saved_content(
                letter, r'<draw:rect[^>]*translate \(([-\d.]+(?:pt|in|cm|mm))'
            )
            return found and abs(points(found.group(1)) - 100) < 0.5

        wait_for("the saved shape, turned and moved", moved)
        check("a turned shape moves so that its box starts at the X typed in (OBJ-29)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)

def inventory_commands(work):
    """The four commands that the inventory of Pages found beyond its
    manuals: Reset Text and Object Handles squares a turned shape with the
    page (VMI-04), Reapply Defaults to Selection gives it back the look of
    a new shape (VMI-02), Show Connection Lines hides and shows the lines
    between linked text boxes (VMI-03), and Ctrl+Shift+A takes the
    selection away (VMI-01)."""
    name = "Inventory.odt"
    writer, app, letter = open_with_a_shape(work, name)
    try:
        Atspi.Value.set_current_value(spin_of(app, "Rotate"), 30)
        wait_for(
            "the shape to turn",
            lambda: abs(Atspi.Value.get_current_value(spin_of(app, "Rotate")) - 30) < 0.5,
        )
        activate("reset-text-handles")
        wait_for(
            "the shape squared with the page",
            lambda: abs(Atspi.Value.get_current_value(spin_of(app, "Rotate"))) < 0.5,
        )
        check("Reset Text and Object Handles takes the turn out of a shape (VMI-04)", True)
        activate("reapply-defaults")
        time.sleep(0.5)
        press("ctrl+s")
        wait_for(
            "the shape saved with the look of a new one",
            lambda: saved_content(letter, r'svg:stroke-color="#000000"')
            and not saved_content(letter, r"rotate \("),
        )
        check(
            "Reapply Defaults to Selection gives the shape the line of a new one (VMI-02)",
            True,
        )
        check("and the shape is saved square with the page (VMI-04)", True)

        activate("connection-lines")
        wait_for("the lines to show", lambda: action_state("connection-lines") == "true")
        activate("connection-lines")
        wait_for("the lines to hide", lambda: action_state("connection-lines") == "false")
        check("Show Connection Lines shows and hides the lines of linked boxes (VMI-03)", True)

        # Back in the text, everything selected and then nothing.
        press("Escape")
        document = find(app, Atspi.Role.TEXT, name)
        press("ctrl+a")
        wait_for("the text selected", lambda: Atspi.Text.get_n_selections(document) > 0)
        press("ctrl+shift+a")
        wait_for("nothing selected", lambda: Atspi.Text.get_n_selections(document) == 0)
        check("Ctrl+Shift+A takes the selection away (VMI-01)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def middle_of(node, name):
    """The middle of a node of the window titled `name`, on the screen."""
    geometry = subprocess.run(
        ["xdotool", "search", "--name", name, "getwindowgeometry", "--shell"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
    return int(window["X"]) + box.x + box.width // 2, int(window["Y"]) + box.y + box.height // 2


def click_node(node, name):
    """Clicks the middle of a node of the window titled `name`."""
    click(*middle_of(node, name))


def reveal(node, name):
    """Scrolls the node of the window titled `name` up into sight, with
    the wheel over it."""
    geometry = subprocess.run(
        ["xdotool", "search", "--name", name, "getwindowgeometry", "--shell"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    for _ in range(20):
        box = Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)
        if box.y + box.height <= int(window["HEIGHT"]) - 60:
            return
        x = int(window["X"]) + box.x + box.width // 2
        y = int(window["Y"]) + int(window["HEIGHT"]) // 2
        subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y), "click", "5"], check=True)
        time.sleep(0.3)


def choose_in_list(app, title, name, keys):
    """Opens the list of the first showing row titled `title`, in the
    window titled `name`, and picks an item with keys."""
    row = wait_for(
        f"the {title} row",
        lambda: inspector_node(app, title, lambda n: n.get_role() == Atspi.Role.COMBO_BOX),
    )
    reveal(row, name)
    click_node(row, name)
    time.sleep(1)
    press(*keys)
    time.sleep(1)


def saved_part(letter, part, pattern):
    """Whether a part of the saved package matches a pattern."""
    try:
        with zipfile.ZipFile(letter) as package:
            content = package.read(part).decode()
    except (zipfile.BadZipFile, KeyError, OSError):
        return False
    return re.search(pattern, content)


def master_objects(work):
    """Arrange, Move Object to Section Layout puts a shape on the master of its
    section, saved in the master page; it is selected again only once
    master objects are made selectable, and goes back to the page with
    Move to Page (INT-05, EST-21)."""
    writer, app, letter = open_with_a_shape(work, "Master.odt")
    try:
        def width_row():
            return inspector_node(app, "Width")

        wait_for("the Metrics group of the Inspector", width_row)
        activate("move-to-master")
        wait_for("the shape no longer selected", lambda: width_row() is None)
        press("ctrl+s")
        wait_for(
            "the shape saved in the master page",
            lambda: saved_part(letter, "styles.xml", r'<style:master-page[^>]*>.*<draw:rect '),
        )
        check("a shape moved to the master is saved in the master page (INT-05)", True)
        check(
            "and no longer on the page",
            not saved_content(letter, r"<draw:rect "),
        )
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Master.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        spot = (
            int(window["X"]) + int(window["WIDTH"]) // 3,
            int(window["Y"]) + int(window["HEIGHT"]) * 3 // 4,
        )
        click(*spot)
        time.sleep(1)
        check("a master object is not selected on the page (EST-21)", width_row() is None)
        activate("masters-selectable")
        click(*spot)
        wait_for("the master object selected", width_row)
        check("once master objects are selectable, a click selects one (EST-21)", True)
        activate("move-to-page")
        press("ctrl+s")
        wait_for(
            "the shape saved on the page again",
            lambda: saved_content(letter, r'<draw:rect [^>]*text:anchor-type="page"'),
        )
        check("Move to Page puts it back on the page (EST-21)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


PAGE_LAYOUT_SETTINGS = (
    b'<?xml version="1.0" encoding="UTF-8"?>'
    b'<office:document-settings '
    b'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
    b'xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" office:version="1.3">'
    b'<office:settings><config:config-item-set config:name="DeskTextSettings">'
    b'<config:config-item config:name="PageLayoutPages" config:type="int">1</config:config-item>'
    b"</config:config-item-set></office:settings></office:document-settings>"
)


def page_layout(work):
    """A page layout document takes no typing in its body, and a page
    break adds a page to it, saved with the count of its pages (INT-03)."""
    writer, app, letter = open_with_a_shape(
        work, "Layout.odt", extra={"settings.xml": PAGE_LAYOUT_SETTINGS}
    )
    try:
        document = find(app, Atspi.Role.TEXT, "Layout.odt")
        before = text_of(document)
        check("a page layout document opens with no body text (INT-03)", before.strip() == "")
        wait_for(
            "the thumbnail of the page",
            lambda: any(n.get_name() == "Page 1" and showing(n) for n in walk(app)),
        )
        check("and with the thumbnails of its pages (INT-03)", True)
        press("Escape")
        type_text("Hello")
        press("Return")
        time.sleep(1)
        check("typing puts no text in its body (INT-03)", text_of(document) == before)
        activate("add-page")
        press("ctrl+s")
        wait_for(
            "the document saved with two pages",
            lambda: saved_part(
                letter,
                "settings.xml",
                r'config:name="PageLayoutPages" config:type="int">2<',
            ),
        )
        check("a page break adds a page to it (INT-03)", True)
        check("and its body still has no text", not saved_content(letter, r"Hello"))
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def copies_of_a_shape(work):
    """Duplicate and Copy and Paste put copies of a selected shape on the
    page, each a little lower and to the right, and they are saved with it
    (OBJ-22)."""
    writer, app, letter = open_with_a_shape(work, "Copies.odt")
    try:
        press("ctrl+d")
        time.sleep(0.5)
        press("ctrl+c")
        press("ctrl+v")
        time.sleep(1)
        press("ctrl+s")
        def corners():
            content = saved_content(letter, r"<draw:rect")
            if not content:
                return None
            with zipfile.ZipFile(letter) as package:
                text = package.read("content.xml").decode()
            rects = re.findall(r"<draw:rect[^>]*>", text)
            if len(rects) != 3:
                return None
            return sorted(
                (
                    round(points(re.search(r'svg:x="([^"]+)"', r).group(1))),
                    round(points(re.search(r'svg:y="([^"]+)"', r).group(1))),
                )
                for r in rects
            )

        found = wait_for("the shape and its two copies saved", corners)
        check(
            "Duplicate and Paste put copies of the shape ten points lower and to the right (OBJ-22)",
            found == [(96, 200), (106, 210), (116, 220)],
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def objects_between_apps(work):
    """A shape copied in one app of Desk pastes in another, a process of
    its own, through the format that the apps share, and keeps its origin
    (IOP-27, IOP-28, IOP-33)."""
    writer, app, letter = open_with_a_shape(work, "Source.odt")
    other = None
    try:
        press("ctrl+c")
        time.sleep(0.5)
        target = work / "Target.odt"
        subprocess.run([str(CONVERT), str(FIXTURE), str(target)], check=True)
        # A bus of its own, so that it is another process and not a
        # window of the first.
        other = subprocess.Popen(
            ["dbus-run-session", "--", str(WRITER), str(target)],
            start_new_session=True,
            # Off the accessibility bus, which the other tests read.
            env={**os.environ, "GTK_A11Y": "none", "NO_AT_BRIDGE": "1"},
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Target.odt", "windowfocus", "--sync"],
            check=True,
        )
        time.sleep(1)
        press("ctrl+v")
        time.sleep(1)
        press("ctrl+s")
        # It moves with the text, like any new object (D-148).
        found = wait_for(
            "the pasted shape saved in the other app",
            lambda: saved_content(
                target,
                r'<draw:rect[^>]*text:anchor-type="paragraph"[^>]*desk:origin="[0-9a-f]+"[^>]*'
                r'svg:x="([0-9.]+)pt"',
            ),
        )
        check("a shape copied in one app of Desk pastes in another (IOP-27, IOP-28)", bool(found))
        # Past the margin of 2 cm and half of the shape. The page is wider
        # than what is in sight, whose middle is at 343 pt when the Inspector
        # has 332 pixels. The fonts change its width.
        middle = float(found.group(1)) + 2 * 72 / 2.54 + 150
        check(
            f"it goes in the middle of what is in sight, at {middle:.0f} pt (D-171)",
            315 < middle < 370,
        )
    finally:
        if other is not None:
            os.killpg(other.pid, signal.SIGTERM)
            other.wait(timeout=10)
        writer.terminate()
        writer.wait(timeout=10)


def styled_text_between_apps(work):
    """Text copied with its paragraph style in one app of Desk pastes in
    another, a process of its own, with that style (IOP-17, IOP-25)."""
    source = work / "StyledSource.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(source)], check=True)
    with zipfile.ZipFile(source) as package:
        files = {n: package.read(n) for n in package.namelist()}
    files["styles.xml"] = files["styles.xml"].replace(
        b"<office:styles>",
        b'<office:styles><style:style style:name="Clip_20_Style" style:display-name="Clip Style" '
        b'style:family="paragraph"><style:text-properties fo:font-weight="bold"/></style:style>',
        1,
    )
    files["content.xml"] = files["content.xml"].replace(
        b"<office:text>",
        b'<office:text><text:p text:style-name="Clip_20_Style">Styled words</text:p>',
        1,
    )
    with zipfile.ZipFile(source, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for n, data in files.items():
            package.writestr(n, data, zipfile.ZIP_DEFLATED)
    writer = subprocess.Popen([str(WRITER), str(source)])
    other = None
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "StyledSource.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "StyledSource.odt", "windowfocus", "--sync"],
            check=True,
        )
        # The first paragraph, with its end.
        press("ctrl+Home", "shift+Down", "ctrl+c")
        time.sleep(0.5)
        target = work / "StyledTarget.odt"
        subprocess.run([str(CONVERT), str(FIXTURE), str(target)], check=True)
        # A bus of its own, so that it is another process and not a
        # window of the first.
        other = subprocess.Popen(
            ["dbus-run-session", "--", str(WRITER), str(target)],
            start_new_session=True,
            env={**os.environ, "GTK_A11Y": "none", "NO_AT_BRIDGE": "1"},
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "StyledTarget.odt", "windowfocus", "--sync"],
            check=True,
        )
        time.sleep(1)
        # In a paragraph of its own at the end.
        press("ctrl+End", "Return", "ctrl+v")
        time.sleep(1)
        press("ctrl+s")
        found = wait_for(
            "the pasted text saved with its style in the other app",
            lambda: saved_content(target, r'<text:p text:style-name="Clip_20_Style">Styled words'),
        )
        check(
            "text copied in one app of Desk pastes in another with its paragraph style (IOP-17, IOP-25)",
            bool(found),
        )
    finally:
        if other is not None:
            os.killpg(other.pid, signal.SIGTERM)
            other.wait(timeout=10)
        writer.terminate()
        writer.wait(timeout=10)

def guide_from_the_ruler(work):
    """A drag from the ruler down onto the page leaves a guide across it,
    saved with the document (OBJ-28); the layout view turns on and off
    (INT-09)."""
    writer, app, letter = open_with_a_shape(work, "Guides.odt")
    try:
        activate("show-layout")
        ruler = wait_for("the ruler", lambda: showing_named(app, "Ruler"))
        geometry = subprocess.run(
            ["xdotool", "search", "--name", "Guides.odt", "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        box = Atspi.Component.get_extents(ruler, Atspi.CoordType.WINDOW)
        x = int(window["X"]) + box.x + box.width * 2 // 5
        y = int(window["Y"]) + box.y + box.height // 2
        subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y), "mousedown", "1"], check=True)
        for step in range(1, 11):
            subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y + step * 15)], check=True)
            time.sleep(0.05)
        subprocess.run(["xdotool", "mouseup", "1"], check=True)
        time.sleep(0.5)
        # Hide Layout hides the rulers too, as in Pages (INT-09).
        activate("show-layout")
        wait_for("the ruler hidden with the layout", lambda: showing_named(app, "Ruler") is None)
        press("ctrl+s")
        wait_for(
            "the guide saved in the settings",
            lambda: saved_part(letter, "settings.xml", r'config:name="Guides"[^>]*>h [0-9.]+(pt|in|cm|mm) 1<'),
        )
        check("a drag from the ruler leaves a guide on its page, saved with it (OBJ-28)", True)
        activate("show-guides")
        wait_for("the guides to hide", lambda: action_state("show-guides") == "false")
        wait_for("Clear All Guides on", lambda: action_enabled("clear-guides"))
        activate("clear-guides")
        wait_for("Clear All Guides off", lambda: not action_enabled("clear-guides"))
        press("ctrl+s")
        wait_for(
            "the page saved with no guide",
            lambda: not saved_part(letter, "settings.xml", r'config:name="Guides"[^>]*>h '),
        )
        check("Clear All Guides takes it away, and is off on a page with none (W124, AC-23)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def screen_view(work):
    """Screen View shows the text in one flow as wide as the window,
    without pages, page breaks or rulers, and View ▸ Screen View again
    shows the pages (PXV-01). The table of contents of the sidebar
    follows the headings as they are typed (PXV-02, W041)."""
    name = "Screen.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    with zipfile.ZipFile(letter) as package:
        files = {n: package.read(n) for n in package.namelist()}
    files["content.xml"] = files["content.xml"].replace(
        b"<office:text>",
        b'<office:text><text:h text:style-name="Heading_20_1" text:outline-level="1">'
        b"Chapter</text:h>",
        1,
    )
    with zipfile.ZipFile(letter, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for n, data in files.items():
            package.writestr(n, data, zipfile.ZIP_DEFLATED)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        # The table of contents of the sidebar changes as a heading is
        # typed (W041).
        activate("contents")
        wait_for("the heading in the sidebar", lambda: showing_named(app, "Chapter"))
        press("ctrl+Home")
        type_text("First ")
        wait_for("the heading typed in the sidebar", lambda: showing_named(app, "First Chapter"))
        check("the table of contents of the sidebar follows the text as it is typed (W041)", True)
        activate("contents")
        press("ctrl+End")
        activate("insert-page-break")
        type_text("Second page")
        wait_for("the text on the second page", lambda: text_of(document).endswith("Second page\n"))

        def height():
            return Atspi.Component.get_extents(document, Atspi.CoordType.WINDOW).height

        # Two pages, one under the other, are taller than the window.
        wait_for("two pages", lambda: height() > 1500)
        wait_for("the ruler", lambda: showing_named(app, "Ruler"))
        press("ctrl+shift+r")
        wait_for("the text in one flow, without the ruler", lambda: showing_named(app, "Ruler") is None)
        wait_for("the flow as high as the window", lambda: height() < 1200)
        # The text is edited as on the pages.
        type_text(" flows")
        wait_for("the text typed in the flow", lambda: text_of(document).endswith("Second page flows\n"))
        activate("text-size", "bigger")
        activate("screen-view")
        wait_for("the pages again", lambda: height() > 1500)
        wait_for("the ruler again", lambda: showing_named(app, "Ruler"))
        check("Screen View flows the text without pages, and the pages come back (W043, PXV-01)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def pages_as_sections(work):
    """In a page layout document each page is a section of its own: the
    thumbnails select a page, and Duplicate copies it with its objects
    after it (EST-16, EST-04)."""
    writer, app, letter = open_with_a_shape(
        work, "Sections.odt", extra={"settings.xml": PAGE_LAYOUT_SETTINGS}
    )
    try:
        thumbnail = wait_for("the thumbnail of the page", lambda: showing_named(app, "Page 1"))
        click_node(thumbnail, "Sections.odt")
        press("ctrl+d")
        wait_for(
            "the thumbnail of the copy",
            lambda: showing_named(app, "Page 2"),
        )
        press("ctrl+s")
        wait_for(
            "the document saved with two pages",
            lambda: saved_part(
                letter,
                "settings.xml",
                r'config:name="PageLayoutPages" config:type="int">2<',
            ),
        )
        check(
            "Duplicate in the thumbnails copies a page with its shape (EST-16)",
            len(re.findall(r"<draw:rect", zipfile.ZipFile(letter).read("content.xml").decode())) == 2,
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def reflection_of_a_shape(work):
    """The Graphic group of the Inspector reflects a selected shape below
    it, at half its opacity, and the reflection is saved (OBJ-38)."""
    writer, app, letter = open_with_a_shape(work, "Reflection.odt")
    try:
        toggle_switch_row(app, "Reflection", "the Graphic group of the Inspector")
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved reflection",
            lambda: saved_content(letter, r'desk:reflection="50%"'),
        )
        check("the reflection of the shape is saved (OBJ-38)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)



def advanced_gradient(work):
    """The Graphic group of the Inspector fills a selected shape with an
    advanced gradient, adds a color halfway along it, and the colors are
    saved (OBJ-41)."""
    writer, app, letter = open_with_a_shape(work, "Gradient.odt")
    try:
        # The list of fills opens, and its last one is the advanced
        # gradient.
        choose_in_list(app, "Fill", "Gradient.odt", ["End", "Return"])
        add = wait_for("the Add Color button", lambda: showing_named(app, "Add Color"))
        Atspi.Action.do_action(add, 0)
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved gradient of three colors",
            lambda: saved_part(
                letter,
                "styles.xml",
                r'<draw:gradient [^>]*><desk:gradient-stop svg:offset="0"[^>]*/>'
                r'<desk:gradient-stop svg:offset="0.5"[^>]*/><desk:gradient-stop svg:offset="1"',
            ),
        )
        check("a color added to an advanced gradient is saved (OBJ-41)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)



def mask_and_frame(work):
    """The Image group of the Inspector masks a selected picture with an
    oval, the Graphic group puts a picture frame around it, and both are
    saved (OBJ-04, OBJ-36)."""
    picture = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/gray.png" xlink:type="simple"/></draw:frame>'
    )
    writer, app, letter = open_with_a_shape(
        work,
        "Masked.odt",
        picture,
        {"Pictures/gray.png": png(16, 16, (128, 128, 128))},
    )
    try:
        # The third shape of the list is the oval.
        choose_in_list(app, "Mask Shape", "Masked.odt", ["Home", "Down", "Down", "Return"])
        # The picture frame is the last of the lines.
        choose_in_list(app, "Stroke", "Masked.odt", ["End", "Return"])
        press("ctrl+s")
        wait_for(
            "the saved mask and frame",
            lambda: saved_content(letter, r'desk:mask-shape="ellipse"')
            and saved_content(letter, r'desk:picture-frame="photo"'),
        )
        check("a picture masked with an oval and framed is saved (OBJ-04, OBJ-36)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)

def choose_ready(app, title, choice):
    """Opens the ready choices named `title` and clicks one."""
    button = wait_for(
        f"the {title} button",
        lambda: inspector_node(app, title, lambda n: n.get_role() == Atspi.Role.TOGGLE_BUTTON),
    )
    Atspi.Action.do_action(button, 0)
    found = wait_for(f"{choice} in {title}", lambda: showing_named(app, choice))
    Atspi.Action.do_action(found, 0)
    time.sleep(0.5)


def artistic_line(work):
    """The Stroke row of the Graphic group draws the line of a shape with
    chalk, one of the artistic lines, and it is saved (B-044). The buttons
    beside the rows open ready lines and shadows (OBJ-35, OBJ-37)."""
    writer, app, letter = open_with_a_shape(work, "Chalk.odt")
    try:
        # After None and the five plain patterns comes Chalk.
        choose_in_list(app, "Stroke", "Chalk.odt", ["Home"] + ["Down"] * 6 + ["Return"])
        press("ctrl+s")
        wait_for(
            "the saved line of chalk",
            lambda: saved_content(letter, r'desk:stroke-style="chalk"')
            and saved_content(letter, r'draw:stroke="solid"'),
        )
        check("a shape drawn with a line of chalk is saved (B-044)", True)
        choose_ready(app, "Ready Strokes", "Round Dots")
        choose_ready(app, "Ready Shadows", "Contact Shadow")
        choose_ready(app, "Ready Fills", "Linen")
        press("ctrl+s")
        wait_for(
            "the saved dots, shadow and texture",
            lambda: saved_content(letter, r'desk:stroke-style="round-dots"')
            and saved_content(letter, r'desk:shadow-kind="contact"')
            and saved_content(letter, r'draw:fill="bitmap"[^>]*style:repeat="repeat"'),
        )
        check("a ready line, shadow and fill are saved (OBJ-35, OBJ-37, OBJ-42)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def shape_library(work):
    """The popover of the Shape button is one list with a title for each
    category, found by the row of categories and by the arrow keys. The
    shape used last, a drawing of the free set, comes first in the
    Suggestions. A shape is saved to My Shapes at once, and named after
    (OBJ-08, W113)."""
    writer, app, letter = open_with_a_shape(work, "Library.odt")

    def node(name, role):
        return next(
            (
                n
                for n in walk(app)
                if n.get_name() == name and n.get_role() == role and showing(n)
            ),
            None,
        )

    def shape(name):
        return node(name, Atspi.Role.PUSH_BUTTON)

    def category(name):
        return node(name, Atspi.Role.TOGGLE_BUTTON)

    def marked(name):
        button = category(name)
        return button and button.get_state_set().contains(Atspi.StateType.PRESSED)

    def focused_shape():
        buttons = (n for n in walk(app) if n.get_role() == Atspi.Role.PUSH_BUTTON)
        focused = (n for n in buttons if n.get_state_set().contains(Atspi.StateType.FOCUSED))
        return next((n.get_name() for n in focused), None)

    def open_library():
        button = wait_for("the Shape button", lambda: category("Shape"))
        Atspi.Action.do_action(button, 0)
        wait_for("the Suggestions", lambda: showing_named(app, "Suggestions"))

    try:
        open_library()
        check("My Shapes is not there while no shape is saved (W113)", not category("My Shapes"))
        subprocess.run(["xdotool", "type", "arrow"], check=True)
        wait_for("the shapes found", lambda: not showing_named(app, "Suggestions"))
        check("a search shows one grid with no titles (W113)", not marked("Basic"))
        Atspi.Action.do_action(category("Animals"), 0)
        wait_for("the category Animals", lambda: marked("Animals") and shape("Dog"))
        # The search field tells of its change a moment after.
        time.sleep(0.5)
        check(
            "a category takes the list to its title, and the Suggestions go out of sight (W113)",
            not showing_named(app, "Suggestions"),
        )
        Atspi.Action.do_action(shape("Dog"), 0)
        wait_for("the closed library", lambda: not category("Animals"))
        open_library()
        # Down goes from the search field to the first shape.
        press("Down")
        first = wait_for("the focus on a shape", focused_shape)
        check("the shape used last is the first of the Suggestions (W113)", first == "Dog")
        press("Right")
        press("Return")
        wait_for("the closed library", lambda: not category("Animals"))
        press("ctrl+s")
        wait_for(
            "the two shapes of the library in the file",
            lambda: saved_content(letter, r"(?s)<draw:rect.*<draw:custom-shape.*<draw:rect"),
        )
        activate("save-to-my-shapes")
        wait_for("the dialog of the name", lambda: showing_named(app, "Rename Shape"))
        subprocess.run(["xdotool", "type", "Seal"], check=True)
        press("Return")
        wait_for("My Shapes with the shape", lambda: marked("My Shapes") and shape("Seal"))
        check("a shape is saved to My Shapes, named and shown (W113)", True)
        saved = Path(os.environ["XDG_DATA_HOME"]) / "desk" / "my-shapes.txt"
        activate("delete-my-shape", saved.read_text().splitlines()[-1].split("\t")[0])
        delete = wait_for("the question", lambda: shape("Delete"))
        check("a shape of My Shapes is not deleted before the answer", "Seal" in saved.read_text())
        Atspi.Action.do_action(delete, 0)
        wait_for("the deleted shape", lambda: "Seal" not in saved.read_text())
        wait_for("the library again", lambda: showing_named(app, "Suggestions"))
        check("My Shapes leaves the library with its last shape (W113)", not category("My Shapes"))
        press("Escape")
        wait_for("the closed library", lambda: not category("Animals"))
        press("ctrl+a")
        activate("save-to-my-shapes")
        wait_for("My Shapes with the shapes", lambda: marked("My Shapes") and shape("Shape"))
        kept = [line.split("\t")[1] for line in saved.read_text().splitlines() if "\t" in line]
        check("three shapes selected are saved as three (W113)", kept == ["Shape"] * 3)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def mask_from_the_menu(work):
    """Mask with Shape of the Arrange menu masks the selected picture with
    a star, and Reset Mask takes the mask off again (OBJ-04)."""
    picture = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="200pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/gray.png" xlink:type="simple"/></draw:frame>'
    )
    writer, app, letter = open_with_a_shape(
        work,
        "Starred.odt",
        picture,
        {"Pictures/gray.png": png(16, 16, (128, 128, 128))},
    )
    try:
        activate("mask-with-shape", "star")
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved star mask",
            lambda: saved_content(letter, r'desk:mask-shape="star \d+ \d+"'),
        )
        check("Mask with Shape of the menu masks a picture with a star (OBJ-04)", True)
        activate("unmask")
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved picture without a mask",
            lambda: saved_content(letter, r"<draw:image")
            and not saved_content(letter, r"desk:mask"),
        )
        check("Reset Mask takes the mask off the picture (OBJ-04)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


# Where the whole image lies from the corner of its frame, in points.
MASK = r'desk:mask="(-?[\d.]+)(?:pt)? (-?[\d.]+)(?:pt)? ([\d.]+)(?:pt)? ([\d.]+)(?:pt)?"'


def window_origin(name):
    """The top left corner of a window on the screen."""
    geometry = subprocess.run(
        ["xdotool", "search", "--name", name, "getwindowgeometry", "--shell"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    return int(window["X"]), int(window["Y"])


def app_answers(app):
    """Waits until the app has answered, after what it had to do before."""
    for _ in walk(app):
        pass
    time.sleep(0.1)


def drag(app, start, end):
    """Drags the pointer from a point of the screen to another."""
    subprocess.run(["xdotool", "mousemove", "--sync", *map(str, start), "mousedown", "1"], check=True)
    for step in range(1, 11):
        at = [str(a + (b - a) * step // 10) for a, b in zip(start, end)]
        subprocess.run(["xdotool", "mousemove", "--sync", *at], check=True)
        time.sleep(0.05)
    # A busy app takes all these moves in at once and only then starts the
    # drag, which finds what is under the pointer by the moves that follow.
    # An answer of the app shows that it has seen those before it.
    for aside in (1, 0, 1, 0):
        app_answers(app)
        at = [str(end[0] + aside), str(end[1])]
        subprocess.run(["xdotool", "mousemove", "--sync", *at], check=True)
    app_answers(app)
    subprocess.run(["xdotool", "mouseup", "1"], check=True)
    time.sleep(0.5)


def adjust_the_image(work):
    """The Adjust Image window opens from the Image tab, its sliders and
    the markers of its levels change the image, and Reset Image takes the
    adjustments away (B-124, W110)."""
    picture = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/gray.png" xlink:type="simple"/></draw:frame>'
    )
    name = "Adjusted.odt"
    writer, app, letter = open_with_a_shape(
        work, name, picture, {"Pictures/gray.png": png(24, 16, (128, 128, 128))}
    )

    def slider(title):
        """The slider of a title in the window, which is drawn last."""
        def look():
            found = [
                n for n in walk(app)
                if n.get_role() == Atspi.Role.SLIDER and n.get_name() == title and showing(n)
            ]
            return found[-1] if found else None
        return wait_for(f"the {title} slider", look)

    def saved(pattern):
        press("ctrl+s")
        return wait_for(pattern, lambda: saved_content(letter, pattern))

    try:
        row = wait_for("the Adjust Image row", lambda: inspector_node(app, "Adjust Image…"))
        exposure = extents(slider("Exposure"))
        x, y = window_origin(name)
        # The wheel over a slider scrolls the tab and leaves its value.
        place = (str(x + exposure.x + exposure.width // 2), str(y + exposure.y + exposure.height // 2))
        subprocess.run(["xdotool", "mousemove", "--sync", *place, "click", "5"], check=True)
        time.sleep(0.5)
        check(
            "the wheel over a slider leaves its value (B-124)",
            Atspi.Value.get_current_value(slider("Exposure")) == 0,
        )
        reveal(row, name)
        click_node(row, name)
        wait_for("the window", lambda: showing_named(app, "Auto Levels"))
        check("Adjust Image opens its window (W110)", True)
        Atspi.Value.set_current_value(slider("Shadows"), 40.0)
        Atspi.Value.set_current_value(slider("Exposure"), -20.0)
        middle = slider("Middle Point")
        box = extents(middle)
        x, y = window_origin(name)
        click(x + box.x + box.width // 2, y + box.y + box.height // 2)
        press("Right", "Right", "Right", "Right", "Right")
        press("Escape")
        wait_for("the window closed", lambda: showing_named(app, "Auto Levels") is None)
        saved(r'desk:image-tone="0 40 0"')
        check("a slider of the window is saved (W110)", True)
        gamma = saved(r'draw:gamma="([\d.]+)%"').group(1)
        check("the middle marker moves with the arrow keys (W110)", float(gamma) != 100)
        check("the Exposure is saved (W110)", saved_content(letter, r'desk:[a-z-]+="[^"]*-20'))
        reset = wait_for("the Reset Image row", lambda: inspector_node(app, "Reset Image"))
        reveal(reset, name)
        click_node(reset, name)
        time.sleep(0.5)
        press("ctrl+s")
        wait_for("the image as it was", lambda: not saved_content(letter, "desk:image-tone|draw:gamma"))
        check("Reset Image takes the adjustments away (B-124)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def images_of_a_gallery(work):
    """The Gallery tab lists the images of a gallery by the names of their
    files: a click shows one, Alt and an arrow move it, and the - button
    takes it out. On the page an arrow steps, and a double click shows a
    bar that sizes the image in its frame (B-124, W111)."""
    colors = {"south": (60, 120, 180), "team": (180, 90, 60), "harbor": (90, 160, 90)}
    images = b"".join(
        f'<desk:gallery-image xlink:href="Pictures/{n}.png" desk:file-name="{n}.png"/>'.encode()
        for n in colors
    )
    gallery = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/south.png" xlink:type="simple"/>'
        b'<desk:gallery desk:shown="0">' + images + b"</desk:gallery></draw:frame>"
    )
    name = "Gallery.odt"
    files = {f"Pictures/{n}.png": png(24, 16, rgb) for n, rgb in colors.items()}
    writer, app, letter = open_with_a_shape(work, name, gallery, files)

    def saved(shown, *names):
        """Whether the file has these images, in this order, and shows the
        one at `shown`."""
        press("ctrl+s")
        order = ".*?".join(f'desk:file-name="{n}.png"' for n in names)
        return saved_content(letter, f'<desk:gallery [^>]*desk:shown="{shown}"[^>]*>.*?{order}')

    try:
        wait_for("the title of a gallery", lambda: context_title(app, "Image Gallery"))
        check(
            "a gallery has the tabs Gallery and Arrange and no Style (W111)",
            showing_named(app, "Gallery")
            and showing_named(app, "Arrange")
            and not showing_named(app, "Style"),
        )
        row = wait_for("the second image", lambda: inspector_node(app, "team.png"))
        reveal(row, name)
        click_node(row, name)
        wait_for("the second image shown", lambda: saved(1, "south", "team", "harbor"))
        check("a click on an image of the list shows it (W111)", True)
        # The row has the keyboard after the click, and keeps it.
        press("alt+Down")
        wait_for("the image moved", lambda: saved(2, "south", "harbor", "team"))
        press("alt+Up")
        wait_for("the image moved back", lambda: saved(1, "south", "team", "harbor"))
        check("Alt and an arrow move an image of the list (W111)", True)
        remove = wait_for("the - button", lambda: inspector_node(app, "Remove the Chosen Images"))
        reveal(remove, name)
        click_node(remove, name)
        wait_for("the image gone", lambda: showing_named(app, "team.png") is None)
        check("the - button takes out the image chosen (W111)", showing_named(app, "2 images"))

        # On the page: the frame starts 96 and 200 points from the corner of
        # the page, which is 24 pixels inside the view, and the extents count
        # from inside the borders of the window, 10 more.
        box = extents(scroll_pane_of(find(app, Atspi.Role.TEXT, name)))
        left, top = window_origin(name)
        left += box.x + 34 + 128
        middle = top + box.y + 34 + 267 + 133
        click(left + 200, middle, count=2)
        wait_for("the bar of the gallery", lambda: showing_named(app, "Done"))
        slider = wait_for("the slider", lambda: showing_named(app, "Size of the Image"))
        Atspi.Value.set_current_value(slider, Atspi.Value.get_current_value(slider) * 2)

        def placed(pattern):
            press("ctrl+s")
            return wait_for(pattern, lambda: saved_content(letter, pattern))

        placed('desk:file-name="harbor.png" desk:image-scale="200%"')
        check("a double click and the slider size the image in its frame (B-124)", True)
        drag(app, (left + 200, middle), (left + 260, middle))
        placed('desk:image-scale="200%" desk:image-x="1[0-9.]+%"')
        check("a drag moves the image in its frame (B-124)", True)
        press("Escape")
        wait_for("the end of the mode", lambda: showing_named(app, "Done") is None)
        check(
            "the last image has no arrow forward (B-124)",
            not click(left + 385, middle) and saved(1, "south", "harbor"),
        )
        click(left + 15, middle)
        wait_for("the image before", lambda: saved(0, "south", "harbor"))
        check("the arrow back shows the image before (B-124)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def mask_on_the_page(work):
    """Edit Mask changes, on the page, the part of an image that shows
    (B-124, D-132): handles and drags for the mask and for the image, a
    bar that follows the page, its slider, Reset and Done."""
    picture = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/gray.png" xlink:type="simple"/></draw:frame>'
    )
    writer, app, letter = open_with_a_shape(
        work,
        "Masked.odt",
        picture,
        {"Pictures/gray.png": png(24, 16, (128, 128, 128))},
    )

    def saved(pattern):
        """The file says so after a save."""
        press("ctrl+s")
        return wait_for(pattern, lambda: saved_content(letter, pattern))

    def bar(name):
        return wait_for(name, lambda: showing_named(app, name))

    try:
        wait_for("the title of the image", lambda: context_title(app, "Image"))
        press("ctrl+shift+m")
        done = bar("Done")
        check(
            "Edit Mask shows its bar below the image (B-124)",
            all(bar(n) for n in ("Move the Mask", "Move the Image", "Size of the Image", "Reset")),
        )
        before = extents(done).y
        # The wheel moves the pages, and the bar with them.
        box = extents(scroll_pane_of(find(app, Atspi.Role.TEXT, "Masked.odt")))
        x, y = window_origin("Masked.odt")
        subprocess.run(
            ["xdotool", "mousemove", "--sync", str(x + box.x + 20), str(y + box.y + box.height // 2)]
            + ["click", "5"],
            check=True,
        )
        wait_for("the bar higher than before", lambda: extents(done).y < before)
        check("the bar follows the page when it scrolls (B-124)", True)
        Atspi.Action.do_action(done, 0)
        wait_for("the end of the mode", lambda: showing_named(app, "Move the Mask") is None)
        press("ctrl+s")
        time.sleep(1)
        check("an image whose mask did not change has none (B-124)", not saved_content(letter, "desk:mask"))

        press("ctrl+shift+m")
        # A drag inside the mask moves the image under it, as in Pages 16.0,
        # whichever of the two buttons is on (D-162).
        box = extents(bar("Move the Mask"))
        right = extents(bar("Done"))
        x += (box.x + right.x + right.width) // 2
        y += box.y - 120
        drag(app, (x, y), (x + 40, y))
        first = saved(MASK).groups()
        check("a drag moves the image under the mask (B-124)", float(first[0]) > 0)
        press("ctrl+z")
        press("ctrl+s")
        wait_for("the image without its mask", lambda: not saved_content(letter, "desk:mask"))
        check("a drag is one step to undo (B-124)", True)
        press("ctrl+shift+z")
        Atspi.Action.do_action(bar("Move the Image"), 0)
        drag(app, (x, y), (x + 60, y))
        wait_for("the image moved", lambda: saved(MASK).groups()[0] != first[0])
        check("with Move the Image a drag moves the image (B-124)", True)
        slider = wait_for("the slider", lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.SLIDER and n.get_name() == "Size of the Image"
                ),
                None,
            ))
        wide = saved(MASK).groups()[2]
        Atspi.Value.set_current_value(slider, Atspi.Value.get_current_value(slider) * 2)
        wait_for("a larger image", lambda: float(saved(MASK).groups()[2]) > float(wide) * 1.9)
        check("the slider doubles the image (B-124)", True)
        Atspi.Action.do_action(bar("Reset"), 0)
        press("ctrl+s")
        wait_for("the whole image", lambda: not saved_content(letter, "desk:mask"))
        check("Reset takes the mask off (B-124)", True)
        press("Return")
        wait_for("the end of the mode", lambda: showing_named(app, "Move the Mask") is None)
        check("Return ends the mode, and the image stays selected (B-124)", context_title(app, "Image"))
        press("ctrl+shift+m")
        bar("Move the Mask")
        press("Escape")
        wait_for("the image no longer selected", lambda: context_title(app, "Image") is None)
        check(
            "Escape ends the mode and the selection (B-124, D-162)",
            showing_named(app, "Move the Mask") is None,
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def different_objects(work):
    """A picture and a shape selected together share the Style tab, with
    neither styles nor a Fill, and the values that they do not share say so
    (OBJ-35, W125). Two shapes go to My Shapes at once (W113)."""
    picture = (
        b'<draw:frame text:anchor-type="page" text:anchor-page-number="1" '
        b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
        b'<draw:image xlink:href="Pictures/gray.png" xlink:type="simple"/></draw:frame>'
    )
    writer, app, letter = open_with_a_shape(
        work,
        "Different.odt",
        picture,
        {"Pictures/gray.png": png(16, 16, (128, 128, 128))},
    )
    try:
        wait_for("the title of the picture", lambda: context_title(app, "Image"))
        activate("insert-shape", "ellipse")
        wait_for("the title of a shape", lambda: context_title(app, "Shape"))
        press("ctrl+a")
        wait_for("the title of both", lambda: context_title(app, "Objects"))
        activate("inspector-tab", "style")
        wait_for("the line for the styles", lambda: showing_named(app, "Multiple Object Types"))
        check("objects of two kinds have no styles (W125)", showing_named(app, "No styles"))
        check("and no fill, as in Pages (OBJ-40)", not showing_named(app, "Fill"))
        check(
            "a value that they do not share says so (OBJ-35)",
            showing_named(app, "Different Values"),
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def extents(node):
    """Where a node is in its window."""
    return Atspi.Component.get_extents(node, Atspi.CoordType.WINDOW)


def scroll_pane_of(node):
    """The scrolled pane that shows a node: the part of the window that
    the pages take."""
    while node is not None and node.get_role() != Atspi.Role.SCROLL_PANE:
        node = node.get_parent()
    return node


def right_of(node):
    """The right edge of a node in its window."""
    box = extents(node)
    return box.x + box.width


def gnome_window(work):
    """The window as the decisions of 13/11 adapt it to GNOME: a header bar
    without customization and the main menu (INT-11), the shortcuts
    dialog of Libadwaita (GNM-11), Ctrl+H for Replace (TXT-12), the
    character styles in the Format pane (STY-02), the language of the text
    in the Inspector (TXT-10), Favorites in the Fonts popover (INT-15),
    and a narrow window that keeps what matters most (GNM-01); and the
    skeleton of interface B: the navigation sidebar as high as the window
    (GNM-12), and the sidebar and then the Inspector covering the pages in
    a narrow window (GNM-01)."""
    name = "Gnome.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        wait_for("the main menu", lambda: showing_named(app, "Main Menu"))
        check(
            "the header bar has the main menu and nothing to customize it (INT-11)",
            showing_named(app, "Customize Toolbar") is None,
        )

        press("ctrl+question")
        wait_for(
            "the shortcuts dialog",
            lambda: showing_named(app, "Apply the style of the key"),
        )
        check("Ctrl+? shows the shortcuts of Libadwaita (GNM-11)", True)
        press("Escape")

        press("ctrl+h")
        wait_for("the replacement field", lambda: showing_named(app, "Find Options"))
        wait_for("Replace All", lambda: showing_named(app, "Replace All"))
        check("Ctrl+H shows Find & Replace with the replacement (TXT-12)", True)
        press("Escape")

        show_inspector(app, True)
        check(
            "the Inspector sets the language of the text (TXT-10)",
            wait_for("the language", lambda: inspector_node(app, "Language")) is not None,
        )
        show_inspector(app, False)

        activate("fonts")
        wait_for("the Fonts popover", lambda: showing_named(app, "Favorites"))
        check("the Fonts popover has Favorites and its star (INT-15)", showing_named(app, "Favorite") is not None)
        press("Escape")
        # The popover opens on the Family row of the Format pane, which
        # stays open after it (step 2 of M+).
        check("win.fonts opens the Format pane", inspector_node(app, "Family") is not None)
        show_inspector(app, False)
        wait_for("the Inspector to close", lambda: inspector_node(app, "Family") is None)

        document = find(app, Atspi.Role.TEXT, name)
        start = extents(document).x
        press("F9")
        content = wait_for("the content button of the sidebar", lambda: showing_named(app, "Pages"))
        check("F9 shows the navigation sidebar with its content button on Pages (GNM-12)", True)
        check(
            "the sidebar is as high as the window, beside the header bar (GNM-12)",
            abs(extents(content).y - extents(showing_named(app, "Main Menu")).y) < 12,
        )
        wait_for("the sidebar to push the pages", lambda: extents(document).x >= start + 150)
        check("the sidebar pushes the pages in a wide window (GNM-12)", True)
        press("F9")
        wait_for("the sidebar to hide", lambda: showing_named(app, "Pages") is None)

        subprocess.run(
            ["xdotool", "search", "--name", name, "windowsize", "640", "600"],
            check=True,
        )
        wait_for("the main menu in the narrow window", lambda: showing_named(app, "Main Menu"))
        check("a narrow window keeps the main controls (GNM-01)", True)
        zoom, _ = wait_for("the zoom", lambda: named_like(app, r"\d+%"))
        count, _ = wait_for("the count", lambda: named_like(app, r"[\d,]+ words?"))
        check(
            "in a narrow window the count sits over the zoom (GNM-13)",
            extents(count).y + extents(count).height <= extents(zoom).y
            and abs(right_of(count) - right_of(showing_named(app, "Zoom In"))) < 40,
        )

        start = extents(document).x
        press("F9")
        wait_for("the sidebar in the narrow window", lambda: showing_named(app, "Pages"))
        check("below 720 px the sidebar covers the pages (GNM-01)", extents(document).x == start)
        press("F9")
        wait_for("the sidebar to hide", lambda: showing_named(app, "Pages") is None)

        pages = scroll_pane_of(document)
        show_inspector(app, True)
        language = wait_for("the Inspector", lambda: inspector_node(app, "Language"))
        check(
            "at 640 px, half of a 1280 × 720 screen, the Inspector sits beside the pages (GNM-01)",
            right_of(pages) <= extents(language).x,
        )
        subprocess.run(
            ["xdotool", "search", "--name", name, "windowsize", "500", "600"],
            check=True,
        )
        # Below 520 px the Inspector closes, and comes back over the pages.
        wait_for("the Inspector to close below 520 px", lambda: inspector_node(app, "Language") is None)
        show_inspector(app, True)
        language = wait_for("the Inspector over the pages", lambda: inspector_node(app, "Language"))
        check(
            "below 520 px the Inspector covers the pages (GNM-01)",
            right_of(pages) > extents(language).x,
        )
        show_inspector(app, False)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


# The buttons of the header bar of interface B, by their names, and the
# ones a window narrower than 720 px puts in the Insert menu (INT-11).
HEADER = ("Sidebar", "Insert", "Find", "Inspector", "Open Documents", "Main Menu")
OBJECTS = ("Table", "Chart", "Text Box", "Shape", "Media", "Comment")


def header_and_menus(work):
    """The header bar of interface B: the Sidebar button, Insert and the
    six objects at the start, Find, the Inspector and the main menu at the
    end (INT-11); the popover of Media with the Media Browser (INT-14);
    Search Commands, which finds every command by name (GNM-10); and no
    warning on a screen of 1280 × 720 or more (GNM-14)."""
    name = "Header.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        wait_for("the Sidebar button", lambda: showing_named(app, "Sidebar"))
        missing = [b for b in HEADER + OBJECTS if showing_named(app, b) is None]
        check(
            "the header bar has Sidebar, Insert, the six objects, Find, the Inspector and the menu (INT-11)",
            not missing,
        )
        sidebar = showing_named(app, "Sidebar")
        objects = [extents(showing_named(app, b)).x for b in ("Insert",) + OBJECTS]
        check(
            "the objects follow Insert at the start of the header bar (INT-11)",
            extents(sidebar).x < objects[0] and objects == sorted(objects),
        )
        check(
            "a screen of 1280 × 720 or more has no warning (GNM-14)",
            warning_of_small_screen(app) is None,
        )

        # Find shows the find bar, and is down while it shows.
        Atspi.Action.do_action(showing_named(app, "Find"), 0)
        wait_for("the find bar", lambda: showing_named(app, "Find Options"))
        check("Find in the header bar shows the find bar (INT-11)", True)
        press("Escape")
        wait_for("the find bar to hide", lambda: showing_named(app, "Find Options") is None)

        # The button inside the menu button of Media has the action.
        media = next(
            n
            for n in walk(app)
            if n.get_name() == "Media" and n.get_role() == Atspi.Role.TOGGLE_BUTTON and showing(n)
        )
        Atspi.Action.do_action(media, 0)
        wait_for("the popover of Media", lambda: showing_named(app, "Choose File…"))
        check(
            "Media opens a popover with the Media Browser and Choose File (INT-14)",
            showing_named(app, "Media Browser") is not None,
        )
        press("Escape")
        wait_for("the popover to close", lambda: showing_named(app, "Choose File…") is None)

        # Ctrl+/ searches the commands; Enter runs the first found.
        press("ctrl+slash")
        wait_for("the command search", lambda: showing_named(app, "Search Commands"))
        type_text("save as")
        # By its name in the register (D-085).
        wait_for("Save As in the search", lambda: showing_named(app, "Save As"))
        check("Search Commands finds the commands of the main menu (GNM-10)", True)
        # A command that is off shows dimmed, and Enter does not run it
        # (B-168 AC-8, D-072): a new document has no password to change.
        press("ctrl+a")
        type_text("change password")
        change = wait_for(
            "Change Password in the search", lambda: showing_named(app, "Change Password…")
        )
        press("Return")
        check(
            "a command that is off shows dimmed and does not run (B-168 AC-8)",
            not change.get_state_set().contains(Atspi.StateType.SENSITIVE)
            and showing_named(app, "Search Commands") is not None,
        )
        press("ctrl+a")
        type_text("page break")
        wait_for("Insert page break in the search", lambda: showing_named(app, "Insert page break"))
        check(
            "Search Commands finds what is in submenus, and says where (GNM-10)",
            showing_named(app, "Save As") is None,
        )
        press("Return")
        wait_for("the command search to close", lambda: showing_named(app, "Search Commands") is None)
        # The count over the document counts the pages, now two.
        activate("count", "pages")
        wait_for("the page break", lambda: showing_named(app, "2 pages"))
        check("a command found runs with Enter (GNM-10)", True)
        activate("count", "words")

        # Documents open as tabs of the window (W013, D-023, D-024): the
        # tab bar shows from the second tab, Ctrl+Page Up goes back,
        # Ctrl+W closes the tab and the window stays.
        check("one document shows no tab bar", not document_tabs(app))
        press("ctrl+t")
        wait_for("the second tab", lambda: len(document_tabs(app)) == 2)
        check("Ctrl+T opens a new document in a tab (D-024)", window_named("Untitled"))
        press("ctrl+Page_Up")
        wait_for("the first tab", lambda: window_named(name))
        check("Ctrl+Page Up shows the tab before, and the window takes its title (D-023)", True)
        press("ctrl+Page_Down")
        wait_for("the new tab", lambda: window_named("Untitled"))
        # A new document has no file to save itself to, so one with changes
        # asks to be saved when its tab closes (DOC-11, DOC-18).
        type_text("New")
        press("ctrl+w")
        wait_for("the question to save", lambda: showing_named(app, "Save Changes?"))
        Atspi.Action.do_action(showing_named(app, "Discard"), 0)
        wait_for("the tab to close", lambda: not document_tabs(app))
        check("Ctrl+W closes the tab and leaves the window (D-023)", window_named(name))
        Atspi.Action.do_action(showing_named(app, "Open Documents"), 0)
        wait_for("the tab overview", lambda: showing_named(app, "New Tab"))
        check("Open Documents shows the open documents (GNM-01)", True)
        press("Escape")
        wait_for("the tab overview to close", lambda: showing_named(app, "New Tab") is None)

        subprocess.run(
            ["xdotool", "search", "--name", name, "windowsize", "700", "600"],
            check=True,
        )
        wait_for("the objects to leave the header bar", lambda: showing_named(app, "Table") is None)
        time.sleep(1)
        # Open Documents leaves with them (B-165 AC-7, mockup 90-narrow-640).
        missing = [b for b in HEADER if b != "Open Documents" and showing_named(app, b) is None]
        check(
            "below 720 px the header bar keeps Insert and leaves out the objects "
            "and Open Documents (INT-11, AC-7)",
            not missing and showing_named(app, "Open Documents") is None,
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


# What the Format pane of text shows in its Style tab, and what the Arrange
# tab of an object shows, in place of the format bar (step 2 of M+).
TEXT_PANE = ("Paragraph Style", "Family", "Size", "Bold", "Italic", "Underline",
             "Strikethrough", "Text Color", "Character Style", "Align Left")
ARRANGE_PANE = ("Bring to Front", "Bring Forward", "Send Backward", "Send to Back",
                "Align, Distribute and Flip", "Group", "Ungroup")


def described(name):
    """An action of the first window of Desk Writer as GTK describes it on
    the session bus: whether it is on, its parameter and its state."""
    return subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Writer",
            "--object-path", "/br/com/brahm/Desk/Writer/window/1",
            "--method", "org.gtk.Actions.Describe", name,
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout


def action_enabled(name):
    """Whether an action of that window can run."""
    return described(name).startswith("((true")


def action_state(name):
    """The state of an action of that window, as text: "true",
    "'styles'"…"""
    out = described(name)
    # (true, '', [<true>],)
    inside = out[out.rfind("[") + 1 : out.rfind("]")]
    return inside.strip().removeprefix("<").removesuffix(">")


# The pages of the navigation sidebar and the actions that show them.
SIDEBAR_PAGES = (("pages", "thumbnails"), ("styles", "styles-drawer"),
                 ("comments", "comments"), ("search", "search"))


def shown_pages():
    """The pages of the sidebar whose actions say they show."""
    return [page for page, action in SIDEBAR_PAGES if action_state(action) == "true"]


def add_page_and_new_style(work):
    """Desk Writer has the options of Pages 15.4 where Pages has them: Add
    Page in the header bar, as in its toolbar, and not in the sidebar
    (GNM-12); and the + of a new style from the selection at the top of
    the menus of paragraph and character styles of the Format pane
    (STY-03) (W002, W011, W073)."""
    name = "AddPage.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])

    def pressed(node):
        Atspi.Action.do_action(node, 0)
        time.sleep(0.5)

    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        add = wait_for("Add Page in the header bar", lambda: showing_named(app, "Add Page"))
        check(
            "Add Page is in the header bar, with the sidebar closed (GNM-12)",
            extents(add).y < extents(document).y,
        )
        before = text_of(document)
        pressed(add)
        # After the page of the cursor, whose last paragraph may go on.
        wait_for("the new page", lambda: len(text_of(document)) > len(before))
        after, caret = text_of(document), caret_of(document)
        check(
            "Add Page adds a blank page to a word processing document (GNM-12)",
            after[caret - 1 : caret + 1] == "\n\n"
            and after.replace("\n", "") == before.replace("\n", ""),
        )
        activate("screen-view")
        wait_for(
            "Add Page to turn off in Screen View",
            lambda: not add.get_state_set().contains(Atspi.StateType.SENSITIVE),
        )
        check("Screen View turns Add Page off (PXV-01)", True)
        activate("screen-view")
        wait_for(
            "Add Page to come back",
            lambda: add.get_state_set().contains(Atspi.StateType.SENSITIVE),
        )
        activate("sidebar")
        wait_for("the sidebar", lambda: showing_named(app, "Pages"))
        check(
            "the sidebar has no Add Page of its own (GNM-12)",
            sum(1 for n in walk(app) if n.get_name() == "Add Page" and showing(n)) == 1,
        )
        activate("sidebar")

        activate("show-inspector")
        styles = wait_for(
            "the Paragraph Style button",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_name() == "Paragraph Style"
                    and n.get_role() == Atspi.Role.TOGGLE_BUTTON
                    and showing(n)
                ),
                None,
            ),
        )
        pressed(styles)
        new = wait_for("the + of the paragraph styles", lambda: showing_named(app, "New Style from Selection"))
        check(
            "the menu of paragraph styles has its heading and + (STY-03)",
            showing_named(app, "Paragraph Styles") is not None,
        )
        pressed(new)
        create = wait_for("the New Paragraph Style dialog", lambda: popover_button(app, "Create"))
        check("+ asks for a new paragraph style (STY-03)", showing_named(app, "New Paragraph Style") is not None)
        pressed(create)
        wait_for("the dialog to close", lambda: popover_button(app, "Create") is None)
        pressed(styles)
        check(
            "the + stays after the styles change (STY-03)",
            wait_for("the + again", lambda: showing_named(app, "New Style from Selection")) is not None,
        )
        press("Escape")

        def style_shown():
            # The name is that of the row the button is in.
            row = styles
            while row is not None and row.get_role() != Atspi.Role.LIST_ITEM:
                row = row.get_parent()
            return row and row.get_name()

        before = style_shown()
        # The items of GTK's menus have no names: the item at place 3
        # applies its style through its action (STY-02).
        activate("paragraph-style", 3)
        after = wait_for("another style on the card", lambda: style_shown() != before and style_shown())
        check(f"a style chosen in the menu shows on its card (STY-02): {before} to {after}", True)
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        # A paragraph with text: that of the page added before has none.
        press("ctrl+Home", "shift+End", "ctrl+b")
        update = wait_for("Update beside the style", lambda: popover_button(app, "Update"))
        check("Update shows when the text differs from its style (STY-06)", True)
        pressed(update)
        wait_for("Update to go away", lambda: popover_button(app, "Update") is None)
        check("Update redefines the style from the selection (STY-06)", True)
        character = next(
            n
            for n in walk(app)
            if n.get_name() == "Character Style"
            and n.get_role() == Atspi.Role.TOGGLE_BUTTON
            and showing(n)
        )
        pressed(character)
        wait_for("the + of the character styles", lambda: showing_named(app, "New Style from Selection"))
        check(
            "the menu of character styles has its heading and + (STY-03)",
            showing_named(app, "Character Styles") is not None,
        )
        press("Escape")
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def sidebar_pages(work):
    """The navigation sidebar of interface B shows the page thumbnails,
    the styles that were the Styles drawer, the comments and the search
    results, one at a time; the View menu and their shortcuts choose them,
    and F9 hides and shows the sidebar with the page it had (INT-18,
    TXT-13, GNM-12). A comment is written there, and shows in a bubble at
    its text (W149)."""
    name = "Sidebar.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+shift+t")
        wait_for("the styles in the sidebar", lambda: shown_pages() == ["styles"])
        wait_for("the paragraph styles", lambda: showing_named(app, "Paragraph Styles"))
        check("Ctrl+Shift+T shows the Styles page of the sidebar, not a drawer (INT-18)", True)
        press("ctrl+shift+alt+c")
        wait_for("the comments in the sidebar", lambda: shown_pages() == ["comments"])
        check(
            "the Comments page takes the place of the styles",
            showing_named(app, "No Comments") is not None
            and showing_named(app, "Paragraph Styles") is None,
        )
        # Ctrl+Shift+K comments on the selection, in a card of the page
        # that takes the keyboard; Ctrl+Return is done with it, and it is
        # saved as an annotation on its text (W149, REV-08).
        press("ctrl+a", "ctrl+shift+k")
        wait_for("the card of the new comment", lambda: showing_named(app, "New Comment"))
        type_text("Why landscape?")
        press("ctrl+Return")
        wait_for(
            "the card of the comment",
            lambda: named_like(app, r"Comment by .+") and showing_named(app, "Why landscape?"),
        )
        check("Ctrl+Shift+K writes a comment on the selection in the sidebar (W149)", True)
        press("ctrl+s")
        wait_for(
            "the saved comment",
            lambda: saved_content(
                letter,
                r"<office:annotation office:name=\"c1\">.*Why landscape\?.*</office:annotation>US Letter"
                r".*<office:annotation-end office:name=\"c1\"/>",
            ),
        )
        check("and it is saved on its text (REV-08)", True)
        press("ctrl+alt+f")
        wait_for("the search results in the sidebar", lambda: shown_pages() == ["search"])
        check(
            "Ctrl+Alt+F shows the Search Results page of the sidebar (TXT-13)",
            showing_named(app, "Search Results") is not None,
        )
        activate("sidebar")
        wait_for("the sidebar to hide", lambda: action_state("sidebar") == "false")
        check("the Sidebar button hides the sidebar (GNM-12)", shown_pages() == [])
        activate("sidebar")
        wait_for("the sidebar to show", lambda: action_state("sidebar") == "true")
        check("and shows it again with the page it had (GNM-12)", shown_pages() == ["search"])
        activate("thumbnails")
        wait_for("the thumbnails", lambda: shown_pages() == ["pages"])
        wait_for(
            "the thumbnail of the first page",
            lambda: any(n.get_name() == "Page 1" and showing(n) for n in walk(app)),
        )
        check("Page Thumbnails turns the sidebar back to the pages (INT-19)", True)
        # Without the Comments page, Next Comment shows the comment in a
        # bubble at its text, and Escape takes it away (W149).
        press("ctrl+Home", "ctrl+alt+k")
        wait_for(
            "the bubble of the comment",
            lambda: showing_named(app, "Previous Comment") and showing_named(app, "Why landscape?"),
        )
        check("Next Comment shows the comment in a bubble at its text (W149)", True)
        press("Escape")
        wait_for("the bubble to go", lambda: showing_named(app, "Why landscape?") is None)
        check("and Escape takes the bubble away", True)
        # B-127, B-129: the keys that Pages has for the changes.
        activate("track-changes")
        press("ctrl+End")
        type_text(" kept")
        press("ctrl+Home", "ctrl+alt+k", "ctrl+alt+k")
        wait_for("the change selected", lambda: action_enabled("accept-change"))
        check("Next Comment stops at a change too (REV-04)", True)
        press("ctrl+alt+a", "ctrl+s")
        wait_for(
            "the change accepted",
            lambda: saved_content(letter, r" kept")
            and not saved_content(letter, r"<text:insertion"),
        )
        check("Ctrl+Alt+A accepts the change (REV-06)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


LONG_DOCUMENT = ROOT / "corpus" / "fixtures" / "pages" / "long-document.pages"


def named_like(app, pattern):
    """The first node that shows with a name matching a pattern, and the
    match."""
    try:
        for node in walk(app):
            found = re.fullmatch(pattern, node.get_name() or "")
            if found and showing(node):
                return node, found
    except GLib.GError:
        pass
    return None


def open_menu_button(node):
    """Opens a menu button: the toggle that it holds takes the action."""
    for part in walk(node):
        try:
            if Atspi.Action.get_n_actions(part) > 0:
                part.do_action(0)
                return
        except (GLib.GError, NotImplementedError, TypeError):
            continue
    fail(f"{node.get_name()} has nothing to press")


def go_to_page_field(app):
    """Opens Go to Page in the View menu of the main menu, by the keys of
    its mnemonics, and gives its field."""
    press("F10")
    wait_for("the main menu", lambda: showing_named(app, "Main Menu"))
    time.sleep(0.5)
    press("v")
    return wait_for(
        "Go to Page",
        lambda: next(
            (
                n
                for n in walk(app)
                if n.get_role() == Atspi.Role.TEXT and n.get_name() == "Go to Page" and showing(n)
            ),
            None,
        ),
    )


def document_controls(work):
    """The controls over the document of window M+, in place of the bottom
    bar (step 3): the zoom between Zoom Out and Zoom In over the end
    corner, the count over the foot of the document, of the document or
    of the selection when text is selected, whose menu chooses what it
    counts and shows the statistics; Go to Page and Navigate By in the
    View menu (GNM-13, INT-07, INT-19, DOC-20)."""
    name = "Long.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(LONG_DOCUMENT), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        zoom, _ = wait_for("the zoom", lambda: named_like(app, r"\d+%"))
        count, found = wait_for("the count", lambda: named_like(app, r"([\d,]+) words"))
        words = int(found.group(1).replace(",", ""))
        pages = scroll_pane_of(document)
        check(
            "the zoom and the count sit over the document, the zoom at the end and the count in the middle (GNM-13)",
            words > 1000
            and showing_named(app, "Zoom Out") is not None
            and showing_named(app, "Zoom In") is not None
            and right_of(count) < extents(zoom).x
            and extents(pages).x < extents(count).x
            and right_of(zoom) <= right_of(pages)
            and extents(zoom).y + extents(zoom).height <= extents(pages).y + extents(pages).height,
        )
        check("there is no bottom bar (GNM-13)", named_like(app, r"Page \d+ of \d+") is None)
        activate("zoom", "1.5")
        wait_for("the zoom to change", lambda: showing_named(app, "150%"))
        check("the zoom over the document shows the zoom chosen (INT-07)", True)
        Atspi.Action.do_action(showing_named(app, "Zoom In"), 0)
        wait_for("the zoom to grow", lambda: named_like(app, r"(1[6-9]\d|[2-9]\d\d)%"))
        check("Zoom In of the pill makes the pages bigger (INT-07)", True)

        field = go_to_page_field(app)
        check("Go to Page is in the View menu (INT-19)", text_of(field) == "1")
        # Its label takes the focus to it by its mnemonic, G.
        press("g")
        wait_for("the focus in Go to Page", lambda: field.get_state_set().contains(Atspi.StateType.FOCUSED))
        press("ctrl+a")
        type_text("6")
        press("Return")
        wait_for("the menu to close", lambda: showing_named(app, "Go to Page") is None)
        field = go_to_page_field(app)
        check("Go to Page shows the page typed (INT-19)", text_of(field) == "6")
        press("Escape")
        press("Escape")
        activate("navigate", True)
        time.sleep(0.5)
        field = go_to_page_field(app)
        check("Next Page goes to the next page (INT-19)", text_of(field) == "7")
        press("Escape")
        press("Escape")
        activate("navigate-by", "section")
        check("Navigate By turns the steps to another kind of place (INT-19)", action_state("navigate-by") == "'section'")
        activate("navigate-by", "page")

        # The main menu gave the focus back to its button: a click puts it
        # in the text again.
        area = extents(scroll_pane_of(document))
        click(area.x + area.width // 2, area.y + area.height // 3)
        # The first word selected: its count alone, with no total, as
        # Pages 15.4 shows it.
        press("ctrl+Home", "ctrl+shift+Right")
        wait_for("the count of the selection", lambda: named_like(app, r"1 word"))
        check("with text selected the count is that of the selection (DOC-20)", True)
        press("ctrl+Home")
        wait_for("the count of the document", lambda: named_like(app, rf"{words:,} words"))
        activate("count", "characters")
        wait_for("the characters", lambda: named_like(app, r"[\d,]+ characters"))
        check("the menu of the count chooses what it counts (DOC-20)", True)
        count, _ = named_like(app, r"[\d,]+ characters")
        # The items of GTK's menus have no names: Show Statistics is the
        # action that the item gives.
        open_menu_button(count)
        press("Escape")
        activate("statistics")
        wait_for("the statistics", lambda: showing_named(app, "Statistics"))
        check("Show Statistics of the count opens the statistics (DOC-20)", True)
        press("Escape")
        activate("count", "words")
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def search_commands(app, query):
    """Opens Search Commands and types `query`."""
    press("ctrl+slash")
    wait_for("the command search", lambda: showing_named(app, "Search Commands"))
    type_text(query)


def format_pane(work):
    """The Format pane of window M+ in place of the format bar (step 2,
    INT-12, INT-13): for text, the paragraph style over the tabs, and in the
    Style tab the font, its size, bold, italic, underline and
    strikethrough, the color, the character style (STY-02) and the
    alignment; for an object, the Arrange tab with its order and the menu
    of aligning, distributing and flipping. Search Commands still finds
    what the menus of the bar had."""
    name = "Pane.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        check("there is no format bar (INT-12)", showing_named(app, "More Formatting") is None)
        show_inspector(app, True)
        wait_for("the Format pane of text", lambda: showing_named(app, "Paragraph Style"))
        missing = [b for b in TEXT_PANE if showing_named(app, b) is None]
        check(
            "the Format pane of text has the style, the font, its size and style, the color, the character style and the alignment (INT-12)",
            not missing,
        )
        search_commands(app, "character style none")
        wait_for("the character styles in Search Commands", lambda: showing_named(app, "None"))
        check("Search Commands finds the character styles (STY-02)", True)
        press("Escape")
        wait_for("the command search to close", lambda: showing_named(app, "Search Commands") is None)

        activate("line-spacing", "200")
        activate("list-style", "bullets")
        time.sleep(1)
        press("ctrl+s")
        wait_for("the saved line spacing", lambda: saved_content(letter, r'fo:line-height="200%"'))
        check("the line spacing is saved (INT-12)", True)
        wait_for("the saved list", lambda: saved_content(letter, r"<text:list "))
        check("the list is saved (INT-12)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)

    writer, app, letter = open_with_a_shape(work, "PaneShape.odt")
    try:
        show_inspector(app, True)
        activate("inspector-tab", "arrange")
        wait_for("the Arrange tab", lambda: showing_named(app, "Bring to Front"))
        missing = [b for b in ARRANGE_PANE if showing_named(app, b) is None]
        check(
            "a selected object has its order, its groups and the Arrange menu in the Arrange tab (INT-12, B-124)",
            not missing,
        )
        activate("object-reflection")
        time.sleep(1)
        press("ctrl+s")
        wait_for("the saved reflection", lambda: saved_content(letter, r'desk:reflection="50%"'))
        check("Reflection reflects the shape (INT-12)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def context_title(app, title):
    """The title of the Inspector over the tabs of Format, if it shows."""
    try:
        return next(
            (
                n
                for n in walk(app)
                if n.get_role() == Atspi.Role.LABEL and n.get_name() == title and showing(n)
            ),
            None,
        )
    except GLib.GError:
        return None


def document_tabs(app):
    """The titles of the document tabs that show in the tab bar; an empty
    list while one document is open, since the bar hides then."""
    return [
        n.get_name() or ""
        for n in walk(app)
        if n.get_role() == Atspi.Role.PAGE_TAB and showing(n) and n.get_name() not in TABS
    ]


def window_named(title):
    """Whether a window has a title that contains title, as xdotool sees it."""
    return subprocess.run(
        ["xdotool", "search", "--name", title], capture_output=True
    ).returncode == 0


def tab_names(app):
    """The names of the tabs of the Inspector that show."""
    return sorted(n.get_name() for n in tab_toggles(app))


def two_level_inspector(work):
    """The Inspector of interface B: Format and Document at the top; under
    Format a title that says what is selected and its tabs, Style, Layout
    and More for text, Style, Text and Arrange for a shape; under Document
    the tabs Document, Section and Info; and a tab by its name from Show
    in Inspector (INT-13)."""
    name = "Levels.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        activate("show-inspector")
        wait_for("the levels of the Inspector", lambda: len(toggles_named(app, LEVELS)) == 2)
        check("the Inspector starts with Format and Document (INT-13)", True)
        wait_for("the title of text", lambda: context_title(app, "Text"))
        check(
            "Format has a title for text and the tabs Style, Layout and More (INT-13)",
            tab_names(app) == ["Layout", "More", "Style"],
        )
        activate("inspector-tab", "layout")
        wait_for("the Layout tab", lambda: showing_named(app, "Default Tabs"))
        check("Show in Inspector opens a tab by its name (INT-13)", True)
        activate("inspector-tab", "info")
        wait_for("the Info tab", lambda: showing_named(app, "Words"))
        check(
            "Document has the tabs Document, Section and Info, with the counts (INT-13)",
            tab_names(app) == ["Document", "Info", "Section"]
            and context_title(app, "Text") is None,
        )
        activate("show-inspector")
        wait_for("Format again", lambda: context_title(app, "Text"))
    finally:
        writer.terminate()
        writer.wait(timeout=10)

    writer, app, letter = open_with_a_shape(work, "LevelsShape.odt")
    try:
        activate("show-inspector")
        wait_for("the title of a shape", lambda: context_title(app, "Shape"))
        check(
            "a selected shape has the title Shape and the tabs Style, Text and Arrange (INT-13)",
            tab_names(app) == ["Arrange", "Style", "Text"],
        )
        activate("inspector-tab", "arrange")
        wait_for("the Arrange tab", lambda: showing_named(app, "Width"))
        check("Arrange has the size and the wrap of the object (INT-13)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


# A shape with a word in it, for the Text tab of a shape (OBJ-13).
SHAPE_WITH_TEXT = (
    b'<draw:rect draw:style-name="Filled" text:anchor-type="page" text:anchor-page-number="1" '
    b'svg:x="96pt" svg:y="200pt" svg:width="300pt" svg:height="200pt">'
    b"<text:p>Shape</text:p></draw:rect>"
)


def style_samples(app):
    """The samples of the object styles, in their order."""
    nodes = walk(find_named(app, "Object Styles"))
    toggles = [n for n in nodes if n.get_role() == Atspi.Role.TOGGLE_BUTTON]
    return [n for n in toggles if n.get_name() != "Style Commands"]


def object_styles(work):
    """The object styles of iWork '09: the Style tab of a shape starts with
    its styles, and choosing one gives the shape its look and keeps it
    linked to the style in the file (MOD-04)."""
    writer, app, letter = open_with_a_shape(work, "ObjectStyles.odt", SHAPE_WITH_TEXT)
    try:
        group = wait_for("the object styles", lambda: inspector_node(app, "Object Styles"))
        check("the Style tab of a shape has the object styles (MOD-04)", group is not None)
        blue = wait_for(
            "the Blue style",
            lambda: inspector_node(app, "Blue", lambda n: n.get_role() == Atspi.Role.TOGGLE_BUTTON),
        )
        Atspi.Action.do_action(blue, 0)
        time.sleep(1)
        press("ctrl+s")
        wait_for(
            "the saved style of the shape",
            lambda: saved_content(letter, r'style:parent-style-name="[^"]*Blue"'),
        )
        check("a chosen style is the parent of the look of the shape (MOD-04)", True)
        # The place after the last style makes one of the look there is.
        add = wait_for(
            "the button of a new style",
            lambda: inspector_node(
                app, "New Style from Selection", lambda n: n.get_role() == Atspi.Role.BUTTON
            ),
        )
        Atspi.Action.do_action(add, 0)
        wait_for(
            "the preview of the new style",
            lambda: inspector_node(
                app, "Style", lambda n: n.get_role() == Atspi.Role.TOGGLE_BUTTON and n.name == "Style"
            ),
        )
        check("the place after the styles makes a style (STY-02)", True)
        # Made bold, the text stays so with Alt and a click on the style, and
        # not with a click.
        press("ctrl+b")
        press("ctrl+s")
        bold = r'fo:font-weight="bold"'
        wait_for("the bold text of the shape", lambda: saved_content(letter, bold))
        style = wait_for(
            "the sample of the new style",
            lambda: inspector_node(app, "Style", lambda n: n.get_role() == Atspi.Role.TOGGLE_BUTTON),
        )
        subprocess.run(["xdotool", "keydown", "alt"], check=True)
        click_node(style, "ObjectStyles.odt")
        subprocess.run(["xdotool", "keyup", "alt"], check=True)
        press("ctrl+s")
        time.sleep(1)
        check("Alt and a click leave the text as it is (B-300)", saved_content(letter, bold))
        click_node(style, "ObjectStyles.odt")
        press("ctrl+s")
        wait_for("the text of the style", lambda: not saved_content(letter, bold))
        check("a click on a style sets the text too (B-300)", True)

        # The keyboard moves the sample that has the focus, and a drag any.
        def place_of_the_new_style():
            names = [n.get_name() for n in style_samples(app)]
            # The samples are made again while one moves.
            return names.index("Style") if "Style" in names else None

        last = wait_for("the sample in its place", place_of_the_new_style)
        press("alt+Left")
        wait_for("the sample a place before", lambda: place_of_the_new_style() == last - 1)
        press("alt+Left")
        wait_for("the sample two places before", lambda: place_of_the_new_style() == last - 2)
        check("Alt and an arrow move a sample, which keeps the focus (B-300)", True)
        time.sleep(0.5)
        ends = [middle_of(style_samples(app)[place], "ObjectStyles.odt") for place in (last - 2, 0)]
        drag(app, *ends)
        wait_for("the sample dropped by the first", lambda: place_of_the_new_style() in (0, 1))
        check("a drag moves a sample (B-300)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def text_of_a_shape(work):
    """The Text tab of a selected shape formats all its text, as the Text
    inspector of Pages does: the font, its style and the alignment
    (OBJ-13)."""
    writer, app, letter = open_with_a_shape(work, "ShapeText.odt", SHAPE_WITH_TEXT)
    try:
        activate("inspector-tab", "text")
        wait_for("the font of the shape", lambda: inspector_node(app, "Family"))
        check("the Text tab of a shape has its font (OBJ-13)", True)
        activate("bold")
        activate("align", "right")
        time.sleep(1)
        press("ctrl+s")
        wait_for("the saved bold text", lambda: saved_content(letter, r'fo:font-weight="bold"'))
        check("Bold with a shape selected makes its text bold (OBJ-13)", True)
        wait_for("the saved alignment", lambda: saved_content(letter, r'fo:text-align="end"'))
        check("the alignment with a shape selected aligns its text (OBJ-13)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


# The warning of a screen smaller than Desk asks for (GNM-14).
SMALL_SCREEN = "The screen is smaller than 1280 × 720, so parts of the window might not fit"


def warning_of_small_screen(app):
    """The title of the warning of a small screen, if it shows: a banner
    that is not revealed still says it shows, with no height."""
    title = showing_named(app, SMALL_SCREEN)
    try:
        return title if title is not None and extents(title).height > 0 else None
    except GLib.GError:
        return None


def small_screen(work):
    """On a screen of 1024 × 600 the first window says that the screen is
    smaller than Desk asks for, Close takes the warning away, and a new
    window does not show it again (GNM-14)."""
    display = ":97"
    screen = subprocess.Popen(
        ["Xvfb", display, "-screen", "0", "1024x600x24"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    name = "Small.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    env = dict(os.environ, DISPLAY=display)
    time.sleep(1)
    writer = subprocess.Popen([str(WRITER), str(letter)], env=env)
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        title = wait_for("the warning of a small screen", lambda: warning_of_small_screen(app))
        check("a screen of 1024 × 600 shows the warning over the first window (GNM-14)", True)
        # Close of the banner is on the line of its title; the window has
        # a Close of its own in the header bar.
        line = extents(title)
        close = next(
            (
                n
                for n in walk(app)
                if n.get_role() == Atspi.Role.PUSH_BUTTON
                and n.get_name() == "Close"
                and showing(n)
                and extents(n).y <= line.y + line.height / 2 <= extents(n).y + extents(n).height
            ),
            None,
        )
        check("the warning has a Close button (GNM-14)", close is not None)
        Atspi.Action.do_action(close, 0)
        wait_for("the warning to go", lambda: warning_of_small_screen(app) is None)
        check("Close takes the warning away (GNM-14)", True)
        # New Window opens a second window of the same app.
        made = subprocess.run(
            [
                "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Writer",
                "--object-path", "/br/com/brahm/Desk/Writer",
                "--method", "org.gtk.Actions.Activate", "new-window", "[]", "{}",
            ],
            capture_output=True,
            text=True,
        )
        check("New Window opens a second window", made.returncode == 0)
        wait_for("the second window", lambda: app.get_child_count() >= 2)
        time.sleep(1)
        check(
            "the warning does not come back in a new window (GNM-14)",
            warning_of_small_screen(app) is None,
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)
        screen.terminate()
        screen.wait(timeout=10)



def tables_and_charts(work):
    """A table from the Insert menu takes typing in its cells, Tab goes
    to the next one and a formula adds them; the Inspector shows the
    Table, Cell and Text tabs, and the screen reader hears the cell. A
    chart from the menu shows the Chart, Axis and Series tabs, and both
    are saved in the file (TAB-01, TAB-02, TAB-22, GRF-01, GRF-03,
    GNM-04). The Table and Chart tabs show the table and chart styles
    (PXV-14, W080), a locked table is not edited (PXV-16), and cells
    dragged onto the page make a new table (TAB-26, PXV-17), with a custom
    format (PXV-18)."""
    name = "Tables.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    # A command that takes a screenshot by a name, for the pull request.
    shots = os.environ.get("DESK_UI_SHOTS")
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        activate("show-inspector")
        activate("insert-table")
        wait_for("the Table tab", lambda: context_title(app, "Table"))
        check(
            "a table shows the tabs Table, Cell, Text and Arrange (TAB-02)",
            tab_names(app) == ["Arrange", "Cell", "Table", "Text"],
        )
        type_text("12")
        press("Tab")
        type_text("30")
        press("Tab")
        # A new table starts in the first cell under its header row, as
        # in Pages 15.4, which has no header column (B-097).
        type_text("=A2+B2")
        press("Return")
        wait_for(
            "the cell for the screen reader",
            lambda: "Table 1" in (document.get_description() or ""),
        )
        check("the screen reader hears the table and the cell (GNM-04)", True)
        if shots:
            subprocess.run([*shots.split(), "table"], check=False)
        press("ctrl+s")
        wait_for(
            "the sum in the saved file",
            lambda: saved_content(letter, r'<table:table-cell [^>]*table:formula="[^"]*A2[^"]*B2[^"]*"')
            and saved_content(letter, r'<table:table-cell [^>]*office:value="42"'),
        )
        check("typing in the cells and a formula reach the file (TAB-01, TAB-22)", True)
        # Selected cells dragged out of the table onto the page make a new
        # table of their own, and leave theirs, as Pages 15.4 moves them
        # (TAB-26, PXV-17).
        type_text("7")
        # The text of a cell is typed in the document itself.
        wait_for("the text of the cell", lambda: text_of(document).strip() == "7")
        box = Atspi.Text.get_character_extents(document, 0, Atspi.CoordType.WINDOW)
        press("Tab", "shift+Tab")
        geometry = subprocess.run(
            ["xdotool", "search", "--name", name, "getwindowgeometry", "--shell"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        window = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
        # The cell goes on to the right of its text, and below it.
        x = int(window["X"]) + box.x + 3 * box.height
        y = int(window["Y"]) + box.y + box.height
        subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y), "mousedown", "1"], check=True)
        for step in range(1, 11):
            subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y - step * 13)], check=True)
            time.sleep(0.05)
        subprocess.run(["xdotool", "mouseup", "1"], check=True)
        time.sleep(0.5)
        press("ctrl+s")
        wait_for(
            "the new table of the dragged cell in the saved file",
            lambda: saved_content(letter, r'(?s)table:name="Table 2".*office:value="7"')
            and len(re.findall(r'office:value="7"', saved_part(letter, "content.xml", "(?s).*").group(0))) == 1,
        )
        check("cells dragged onto the page make a new table and leave theirs (TAB-26, PXV-17)", True)
        # Create Custom Format, at the end of the Data Format menu, keeps a
        # format under a name in the settings of the file and gives it to
        # the cells (PXV-18).
        choose_in_list(app, "Data Format", name, ["End", "Return"])
        ok = wait_for(
            "the Create Custom Format sheet",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.BUTTON and n.get_name() == "Done" and showing(n)
                ),
                None,
            ),
        )
        Atspi.Action.do_action(ok, 0)
        press("ctrl+s")
        wait_for(
            "the custom format in the saved file",
            lambda: saved_part(letter, "settings.xml", r'config:name="CustomFormats"[^>]*>[^<]*Custom Format 1'),
        )
        check("Create Custom Format keeps a format by name in the file (PXV-18)", True)
        # The Table tab shows the table styles, and Create Style keeps the
        # look of the table as a new one, saved as an ODF table template
        # (PXV-14).
        wait_for("the table styles of the Table tab", lambda: inspector_node(app, "Blue"))
        create = wait_for("the Create Style button", lambda: showing_named(app, "Create Style"))
        Atspi.Action.do_action(create, 0)
        press("ctrl+s")

        def template_saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    styles = package.read("styles.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return 'table:name="Table Style 1"' in styles

        wait_for("the new table style in the saved file", template_saved)
        check("the Table tab shows the table styles and Create Style keeps one (PXV-14)", True)
        # A table that stays on its page can be locked (D-148). Lock leaves
        # it selected as an object, with the Arrange tab alone until Unlock,
        # and the file keeps it locked (PXV-16).
        wait_for("the Arrange tab", lambda: tab_shown(app, "arrange", "Bring to Front"))
        choose_in_list(app, "Placement", name, ["Home", "Return"])
        wait_for("the Table tab again", lambda: tab_shown(app, "table", "Create Style"))
        activate("lock")
        wait_for(
            "the Arrange tab alone for a locked table",
            lambda: showing_named(app, "Bring to Front") and not showing_named(app, "Create Style"),
        )
        press("ctrl+s")
        wait_for(
            "the locked table in the saved file",
            lambda: saved_content(letter, r'style:protect="position size"'),
        )
        activate("unlock")
        wait_for("the Table tab to come back", lambda: showing_named(app, "Create Style"))
        check("a locked table is not edited and the file keeps the lock (PXV-16)", True)
        activate("insert-chart-kind", "pie")
        wait_for("the Chart tab", lambda: context_title(app, "Chart"))
        check(
            "a pie shows the tabs Chart, Wedges and Arrange (GRF-03)",
            tab_names(app) == ["Arrange", "Chart", "Wedges"],
        )
        if shots:
            subprocess.run([*shots.split(), "chart"], check=False)
        press("ctrl+s")

        def chart_saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    # A chart is in the folder named after its object.
                    return any(
                        name.startswith("Object ") and name.endswith("/content.xml")
                        for name in package.namelist()
                    )
            except (zipfile.BadZipFile, OSError):
                return False

        wait_for("the chart in the saved file", chart_saved)
        check("the chart is saved as a chart of ODF (GRF-01)", True)
        # The Chart tab shows the chart styles, and Create Style keeps the
        # look of the chart after them, in the settings of the file (W080).
        wait_for("the chart styles of the Chart tab", lambda: showing_named(app, "Orange"))
        wait_for("the style of the chart", lambda: showing_named(app, "Blue (default)"))
        activate("create-chart-style")
        wait_for("whose looks it takes", lambda: showing_named(app, "All Series Styles (6)"))
        press("Return")
        wait_for("the new style as that of the chart", lambda: showing_named(app, "Chart Style 1"))
        press("ctrl+s")

        def chart_style_saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    return "ChartStyles" in package.read("settings.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False

        wait_for("the new chart style in the saved file", chart_style_saved)
        check("the Chart tab shows the chart styles and Create Style keeps one (W080, T127)", True)
        # Insert Equation writes LaTeX with a preview of it, and the equation
        # is saved as MathML with its LaTeX (W104, PXV-22). It is off while
        # the chart is selected, as in Pages (D-207), and goes on the page
        # beside a shape.
        activate("insert-shape", "ellipse")
        wait_for("the shape", lambda: context_title(app, "Shape"))
        activate("insert-equation")
        wait_for("the equation editor", lambda: find(app, Atspi.Role.TEXT, "Equation"))
        type_text("x^2 + 1")

        def in_editor(node):
            while node is not None:
                if node.get_name() == "Insert Equation" and node.get_role() != Atspi.Role.LABEL:
                    return True
                node = node.get_parent()
            return False

        insert = wait_for(
            "the Insert button of the editor",
            lambda: next(
                (
                    n
                    for n in walk(app)
                    if n.get_role() == Atspi.Role.BUTTON
                    and n.get_name() == "Insert"
                    and showing(n)
                    and n.get_state_set().contains(Atspi.StateType.SENSITIVE)
                    and in_editor(n)
                ),
                None,
            ),
        )
        if shots:
            subprocess.run([*shots.split(), "equation-editor"], check=False)
        Atspi.Action.do_action(insert, 0)
        wait_for("the Style tab of the equation", lambda: context_title(app, "Equation"))
        check(
            "an equation shows the tabs Style and Arrange (W104)",
            tab_names(app) == ["Arrange", "Style"],
        )
        press("ctrl+s")

        def equation_saved():
            try:
                with zipfile.ZipFile(letter) as package:
                    return any(
                        name.startswith("Equation ") and name.endswith("/content.xml")
                        for name in package.namelist()
                    )
            except (zipfile.BadZipFile, OSError):
                return False

        wait_for("the equation in the saved file", equation_saved)
        check(
            "Insert Equation writes LaTeX, saved as MathML with it (W104)",
            saved_content(letter, r'desk:latex="x\^2 \+ 1"'),
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)



def versions_of(work):
    """The versions that Desk keeps, by why they were kept: the end of
    their file names, as "opened" (DOC-11)."""
    root = Path(os.environ["XDG_DATA_HOME"]) / "desk" / "versions"
    return sorted(p.stem.split("-", 2)[2] for p in root.glob("*/*") if p.is_file())


def automatic_saving(work):
    """A document with a file saves itself as it is edited, keeps the
    file as it was opened as a version, keeps one more with Ctrl+S, goes
    back to an older one from Browse Versions, and closes without asking
    (DOC-11, D-001, step 5 of window M+)."""
    root = Path(os.environ["XDG_DATA_HOME"]) / "desk" / "versions"
    shutil.rmtree(root, ignore_errors=True)
    name = "Saving.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+End")
        type_text(" autosaved")
        wait_for("the document to save itself", lambda: saved_content(letter, "autosaved"))
        check("a document with a file saves itself as it is edited, without Ctrl+S (W020, DOC-11)", True)
        # The file is written on another thread, and the window takes in
        # the end of the write just after (B-058).
        wait_for("the title to show no unsaved changes", lambda: not window_named("•"))
        check("and its title shows no unsaved changes (DOC-11)", True)
        check("the file as it was opened is kept as a version (DOC-11)", versions_of(work) == ["opened"])
        press("ctrl+s")
        wait_for("a version kept", lambda: versions_of(work) == ["opened", "saved"])
        check("Ctrl+S keeps a version, as Cmd-S of iWork (DOC-11)", True)

        activate("versions")
        wait_for("the versions", lambda: showing_named(app, "When the document was opened"))
        check("Browse Versions lists the versions (DOC-11)", showing_named(app, "Kept with Save"))
        restore = sorted(
            (
                n
                for n in walk(app)
                if n.get_role() == Atspi.Role.BUTTON and n.get_name() == "Restore" and showing(n)
            ),
            key=lambda n: extents(n).y,
        )
        # The oldest is the last: the file as it was opened.
        Atspi.Action.do_action(restore[-1], 0)
        wait_for("the document as it was opened", lambda: not saved_content(letter, "autosaved"))
        check("Restore puts an older version in place of the document (DOC-11)", True)
        check(
            "and keeps what it held as a version first (DOC-11)",
            versions_of(work) == ["auto", "opened", "saved"],
        )

        press("ctrl+End")
        type_text(" again")
        press("ctrl+w")
        wait_for("the window to close", lambda: writer.poll() is not None or not window_named(name))
        check("the tab of a document that saves itself closes without asking (DOC-11)", True)
        check("and what was typed last is in the file", saved_content(letter, "again"))
    finally:
        writer.terminate()
        writer.wait(timeout=10)

def with_merge_source(letter, kind, source):
    """Makes a file the source of the mail merge of a saved document, as
    Populate With does (MAL-04)."""
    with zipfile.ZipFile(letter) as package:
        files = {n: package.read(n) for n in package.namelist()}
    items = (
        f'<config:config-item config:name="MergeSourceKind" config:type="string">{kind}</config:config-item>'
        f'<config:config-item config:name="CurrentDatabaseDataSource" config:type="string">{source}</config:config-item>'
    ).encode()
    settings = files.get("settings.xml")
    opening = b'config:name="DeskTextSettings">'
    if settings and opening in settings:
        settings = settings.replace(opening, opening + items, 1)
    else:
        settings = settings or (
            b'<?xml version="1.0" encoding="UTF-8"?><office:document-settings '
            b'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
            b'xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" office:version="1.4">'
            b"<office:settings></office:settings></office:document-settings>"
        )
        settings = settings.replace(
            b"</office:settings>",
            b'<config:config-item-set config:name="DeskTextSettings">' + items
            + b"</config:config-item-set></office:settings>",
            1,
        )
    files["settings.xml"] = settings
    with zipfile.ZipFile(letter, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), files.pop("mimetype"))
        for n, data in files.items():
            package.writestr(n, data, zipfile.ZIP_DEFLATED)


def mail_merge(work):
    """Mail Merge of the Document tab (MAL-04, MAL-07): a merge field put
    from the Insert menu shows its name; with a spreadsheet as the source,
    the Preview shows the data of each record, its arrows step through
    them, and Merge opens a new document."""
    name = "MergeLetter.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    clients = work / "Clients.csv"
    clients.write_text("First Name,City\nAna,Lisboa\nBruno,Porto\n")
    with_merge_source(letter, "spreadsheet", clients)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+End")
        activate("insert-merge-field", "First Name")
        wait_for(
            "the merge field in the text",
            lambda: text_of(document) == "US Letter, landscapeFirst Name\n",
        )
        check("a merge field without data shows its name (MAL-01, MAL-07)", True)
        show_inspector(app, True)
        activate("inspector-tab", "document")
        wait_for("Mail Merge", lambda: showing_named(app, "Populate With"))
        check(
            "the Document tab has Mail Merge, with its source (MAL-04)",
            showing_named(app, "Clients.csv") is not None,
        )
        toggle_switch_row(app, "Preview", "the Preview switch")
        wait_for(
            "the first record in the field",
            lambda: text_of(document) == "US Letter, landscapeAna\n",
        )
        check("the Preview shows the data of the first record (MAL-04)", True)
        step = wait_for("the arrow of the next record", lambda: showing_named(app, "Next Record"))
        Atspi.Action.do_action(step, 0)
        wait_for(
            "the second record in the field",
            lambda: text_of(document) == "US Letter, landscapeBruno\n",
        )
        check("the arrows of the Preview step through the records (MAL-04)", True)
        # An edit ends the preview.
        activate("insert-merge-field", "City")
        wait_for(
            "the fields as they are",
            lambda: text_of(document) == "US Letter, landscapeFirst NameCity\n",
        )
        check("an edit ends the preview (MAL-04)", True)
        activate("save")
        wait_for(
            "the saved field",
            lambda: saved_content(letter, r'text:column-name="First Name"'),
        )
        check(
            "the merge field is saved as a field of ODF, without the data (MAL-04)",
            bool(saved_content(letter, r"&lt;First Name&gt;")),
        )
        activate("mail-merge")
        wait_for("the merged document", lambda: window_named("Merged Document"))
        check("Merge opens a new document (MAL-04)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)



def contacts_of_the_desktop(work):
    """The contacts of the desktop as the source of a mail merge, from
    Evolution Data Server: those of a group fill the Preview, and the
    person's own card the sender fields (MAL-01, MAL-04)."""
    name = "ContactsLetter.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    with_merge_source(letter, "contacts", "Clients")
    eds = subprocess.Popen(
        [sys.executable, "-I", str(Path(__file__).parent / "helpers" / "fake_eds.py")],
        stdout=subprocess.PIPE,
        text=True,
    )
    writer = None
    try:
        check("the contacts of the desktop are ready", eds.stdout.readline().strip() == "ready")
        writer = subprocess.Popen([str(WRITER), str(letter)])
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+End")
        activate("insert-merge-field", "First Name")
        activate("insert-sender-field", "Company")
        wait_for(
            "the fields with their names",
            lambda: text_of(document) == "US Letter, landscapeFirst NameCompany\n",
        )
        check("the sender fields show their names until the person asks for their card (MAL-01)", True)
        # GNOME keeps no card marked as one's own: it is the card of the
        # name the system gives the person, when it gives one.
        own = GLib.get_real_name() not in ("", "Unknown")
        sender = "Desk & Co." if own else "Company"
        show_inspector(app, True)
        activate("inspector-tab", "document")
        wait_for("Mail Merge", lambda: showing_named(app, "Populate With"))
        check(
            "the source is a group of the contacts (MAL-04)",
            showing_named(app, "Clients") is not None,
        )
        toggle_switch_row(app, "Preview", "the Preview switch")
        wait_for(
            "the contact of the group in the field",
            lambda: text_of(document) == f"US Letter, landscapeAna{sender}\n",
        )
        check(
            "the Preview shows the contacts of the group alone (MAL-04)",
            showing_named(app, "1 of 1") is not None,
        )
        check("the Preview fills the sender fields with the person's own card (MAL-01)", own)
        toggle_switch_row(app, "Preview", "the Preview switch")
        wait_for(
            "the fields as they are",
            lambda: text_of(document) == "US Letter, landscapeFirst NameCompany\n",
        )
        activate("field-merge-own-card")
        wait_for(
            "the sender field filled",
            lambda: text_of(document) == f"US Letter, landscapeFirst Name{sender}\n",
        )
        check("Fill With My Card fills the sender fields (MAL-01)", True)
    finally:
        if writer is not None:
            writer.terminate()
            writer.wait(timeout=10)
        eds.terminate()
        eds.wait(timeout=10)

def locked_and_protected(work):
    """Lock Document keeps the document from edits, with a banner that
    unlocks it, and the file keeps the lock (W027, DOC-17); a document
    with a password asks for it, with its hint, before it opens (W026,
    DOC-08)."""
    letter = work / "Locked.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Locked.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Locked.odt", "windowfocus", "--sync"],
            check=True,
        )
        before = text_of(document)

        def unlock_on():
            # The banner of a locked document has Unlock, which is off
            # when the document is not locked.
            button = next(
                (n for n in walk(app) if n.get_role() == Atspi.Role.PUSH_BUTTON
                 and n.get_name() == "Unlock"),
                None,
            )
            return button is not None and button.get_state_set().contains(Atspi.StateType.SENSITIVE)

        check("Unlock is off in a document that is not locked", not unlock_on())
        activate("lock-document")
        wait_for("Unlock in the banner of a locked document", unlock_on)
        press("ctrl+End", "BackSpace", "Return")
        check("a locked document takes no edit (W027)", text_of(document) == before)
        press("ctrl+s")
        wait_for(
            "the lock in the saved file",
            lambda: saved_part(letter, "settings.xml", r'config:name="LoadReadonly"[^>]*>true<'),
        )
        check("the file keeps the lock (DOC-17)", True)
        activate("unlock-document")
        wait_for("Unlock to turn off", lambda: not unlock_on())
        press("BackSpace")
        wait_for("an edit once unlocked", lambda: text_of(document) != before)
        check("Unlock lets the document be edited again (W027)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)
    secret = work / "Secret.odt"
    shutil.copy(ROOT / "corpus" / "fixtures" / "odf" / "libreoffice-aes-cbc.odt", secret)
    writer = subprocess.Popen([str(WRITER), str(secret)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the question of the password", lambda: showing_named(app, "Password Required"))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Desk Writer", "windowfocus", "--sync"],
            check=True,
        )
        press("w", "r", "o", "n", "g", "Return")
        wait_for(
            "the wrong password said",
            lambda: showing_named(app, "The password is incorrect. Try again."),
        )
        press("d", "e", "s", "k", "Return")
        document = wait_for(
            "the document opened with its password",
            lambda: find(app, Atspi.Role.TEXT, "Secret.odt"),
        )
        check(
            "a document with a password opens once it is given (W026, DOC-08)",
            text_of(document).startswith("Chapter & One"),
        )
        def changed():
            with zipfile.ZipFile(secret) as package:
                return package.getinfo("content.xml").file_size

        size = changed()
        press("ctrl+End", "BackSpace", "ctrl+s")

        def saved_encrypted():
            try:
                with zipfile.ZipFile(secret) as package:
                    names = package.namelist()
                    manifest = package.read("META-INF/manifest.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False
            return (
                "Desk/PasswordHint.txt" not in names
                and not any(n.startswith("Thumbnails/") for n in names)
                and manifest.count("<manifest:encryption-data") >= 3
            )

        wait_for("the document saved again with its password", lambda: saved_encrypted() and changed() != size)
        check("a document saves again with its password and no preview (W026)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)



def my_templates(work):
    """File > Save as Template adds the document to My Templates of the
    template chooser, which starts a new document from it, with no file
    (W023, W018, DOC-13)."""
    model = work / "Model.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(model)], check=True)
    templates = Path(os.environ["XDG_DATA_HOME"]) / "desk" / "templates"
    writer = subprocess.Popen([str(WRITER), str(model)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Model.odt"),
        )
        text = text_of(document)
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Model.odt", "windowfocus", "--sync"],
            check=True,
        )
        activate("save-as-template")
        wait_for("Save as Template", lambda: showing_named(app, "Save as Template"))
        press("Return")
        wait_for("the name of the template", lambda: showing_named(app, "Add to Template Chooser"))
        press("Return")
        wait_for("the template in My Templates", lambda: (templates / "Model.ott").is_file())
        with zipfile.ZipFile(templates / "Model.ott") as package:
            media_type = package.read("mimetype").decode()
        check(
            "Save as Template adds an OpenDocument template to My Templates (W023, DOC-13)",
            media_type == "application/vnd.oasis.opendocument.text-template",
        )
        press("ctrl+shift+n")

        def card():
            return next(
                (n for n in walk(app) if n.get_role() == Atspi.Role.PUSH_BUTTON
                 and n.get_name() == "Model" and showing(n)),
                None,
            )

        wait_for("the template in the chooser of a new window", card).do_action(0)
        untitled = wait_for(
            "a new document from the template",
            lambda: next(
                (n for n in walk(app) if n.get_role() == Atspi.Role.TEXT
                 and n.get_name() == "Untitled" and showing(n)),
                None,
            ),
        )
        check(
            "a template of My Templates starts a new document with its text (W018)",
            text_of(untitled) == text,
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def envelopes(work):
    """Stationery of the template chooser starts a new document from an
    envelope (W035, W018)."""
    model = work / "Envelope.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(model)], check=True)
    writer = subprocess.Popen([str(WRITER), str(model)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Envelope.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Envelope.odt", "windowfocus", "--sync"],
            check=True,
        )
        press("ctrl+shift+n")

        def card():
            return next(
                (n for n in walk(app) if n.get_role() == Atspi.Role.PUSH_BUTTON
                 and n.get_name() == "Classic Envelope" and showing(n)),
                None,
            )

        wait_for("Classic Envelope in Stationery", card).do_action(0)

        untitled = wait_for(
            "a new document from the envelope",
            lambda: next(
                (n for n in walk(app) if n.get_role() == Atspi.Role.TEXT
                 and n.get_name() == "Untitled" and showing(n)),
                None,
            ),
        )
        check(
            "Classic Envelope of Stationery starts a new document (W035, W018)",
            untitled is not None,
        )
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def convert_to_page_layout(work):
    """Convert to Page Layout asks first, then takes the body away and
    saves a page layout document (W017)."""
    letter = work / "Convert.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        document = wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Convert.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Convert.odt", "windowfocus", "--sync"],
            check=True,
        )
        activate("convert-to-page-layout")

        def button():
            return next(
                (n for n in walk(app) if n.get_role() == Atspi.Role.PUSH_BUTTON
                 and n.get_name() == "Convert" and showing(n)),
                None,
            )

        wait_for("the question of Convert to Page Layout", button).do_action(0)
        wait_for("the body taken away", lambda: text_of(document).strip() == "")
        check("Convert to Page Layout takes the text of the body away (W017)", True)
        press("ctrl+s")

        def saved_as_layout():
            try:
                with zipfile.ZipFile(letter) as package:
                    return "PageLayoutPages" in package.read("settings.xml").decode()
            except (zipfile.BadZipFile, KeyError, OSError):
                return False

        wait_for("the page layout document saved", saved_as_layout)
        check("the converted document is saved as a page layout document (W017)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


def reduce_file_size(work):
    """Reduce File Size says so when the document has no images, movies
    or audio (W029)."""
    letter = work / "Reduce.odt"
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for(
            "the document in the accessibility tree",
            lambda: find(app, Atspi.Role.TEXT, "Reduce.odt"),
        )
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", "Reduce.odt", "windowfocus", "--sync"],
            check=True,
        )
        activate("reduce-file-size")

        def told():
            return next(
                (n for n in walk(app) if n.get_name() == "Nothing to Reduce" and showing(n)),
                None,
            )

        wait_for("the alert of Reduce File Size", told)
        check("Reduce File Size says when there is nothing to reduce (W029)", True)
    finally:
        writer.terminate()
        writer.wait(timeout=10)


# The roles of the controls that a screen reader must be able to name.
CONTROLS = {
    Atspi.Role.PUSH_BUTTON,
    Atspi.Role.TOGGLE_BUTTON,
    Atspi.Role.CHECK_BOX,
    Atspi.Role.RADIO_BUTTON,
    Atspi.Role.COMBO_BOX,
    Atspi.Role.SPIN_BUTTON,
    Atspi.Role.SLIDER,
    Atspi.Role.ENTRY,
    Atspi.Role.PASSWORD_TEXT,
    Atspi.Role.LINK,
}


def unnamed_controls(app):
    """The controls that show and have no name a screen reader can say,
    each with the names of the nodes above it, to find it by."""
    found = []

    def visit(node, path, depth=0):
        if node is None or depth > 60:
            return
        # The application itself does not show; what is under it does.
        if node.get_role() != Atspi.Role.APPLICATION and not showing(node):
            return
        name = (node.get_name() or "").strip()
        if node.get_role() in CONTROLS and not name and not node.get_description():
            found.append(" > ".join(p for p in path[-3:] if p) + f" > {node.get_role_name()}")
        for i in range(node.get_child_count()):
            visit(node.get_child_at_index(i), path + [name], depth + 1)

    visit(app, [])
    return found


def accessibility_pass(work):
    """Every control of the window, the toolbar and each tab of the
    Inspector, for text and for a picture, has a name a screen reader
    says (W163, GNM-04)."""
    name = "Access.odt"
    letter = work / name
    subprocess.run([str(CONVERT), str(FIXTURE), str(letter)], check=True)
    writer = subprocess.Popen([str(WRITER), str(letter)])
    unnamed = set()
    try:
        app = wait_for("Desk Writer on the accessibility bus", lambda: app_named("desk-writer"))
        wait_for("the document", lambda: find(app, Atspi.Role.TEXT, name))
        subprocess.run(
            ["xdotool", "search", "--sync", "--name", name, "windowfocus", "--sync"],
            check=True,
        )
        unnamed.update(unnamed_controls(app))
        activate("show-inspector")
        wait_for("the levels of the Inspector", lambda: len(toggles_named(app, LEVELS)) == 2)
        for tab, shown in (
            ("style", None),
            ("layout", "Default Tabs"),
            ("more", None),
            ("document", None),
            ("section", None),
            ("info", "Words"),
        ):
            activate("inspector-tab", tab)
            if shown is not None:
                wait_for(f"the {tab} tab", lambda: showing_named(app, shown))
            else:
                time.sleep(0.8)
            unnamed.update(f"{tab}: {c}" for c in unnamed_controls(app))
    finally:
        writer.terminate()
        writer.wait(timeout=10)

    writer, app, letter = open_with_a_shape(work, "AccessShape.odt")
    try:
        activate("show-inspector")
        wait_for("the title of a shape", lambda: context_title(app, "Shape"))
        for tab in ("style", "text", "arrange"):
            activate("inspector-tab", tab)
            time.sleep(0.8)
            unnamed.update(f"shape {tab}: {c}" for c in unnamed_controls(app))
    finally:
        writer.terminate()
        writer.wait(timeout=10)
    for control in sorted(unnamed):
        print(f"  unnamed: {control}")
    check("every control of the window has a name (W163, GNM-04)", not unnamed)


if __name__ == "__main__":
    main()

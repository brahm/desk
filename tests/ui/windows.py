#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""The windows and the tabs of the three apps, the tabs of the Inspector,
Go to Page and the keys of the views (B-128, B-152, D-102).

Run it with ci/ui-test.sh, which starts a display and the accessibility
bus.
"""

import subprocess
import sys
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from helpers.chooser import start_blank  # noqa: E402
from rows import App  # noqa: E402
from tables import check, frames, press, type_text, wait_for, walk  # noqa: E402

# The names of the rows of each app: Move Tab to New Window and Merge All
# Windows, and the next and the previous tab of the Inspector.
ROWS = {
    "Writer": ("PS-0343, PS-1327", "PS-0344", "PS-0764, PS-0765, PS-1328, PS-1329"),
    "Slides": ("KS-0257", "KS-0258", "KS-0211, KS-1045, KS-1046"),
    "Tables": ("NS-0274", "NS-0275", "NS-0242"),
}


def inspector_tabs(app):
    """The names of the tabs in front of the Inspector."""
    found = []
    for node in walk(app.tree):
        try:
            states = node.get_state_set()
            if (node.get_role() == Atspi.Role.PAGE_TAB and states.contains(Atspi.StateType.CHECKED)
                    and states.contains(Atspi.StateType.SHOWING)):
                found.append(node.get_name())
        except GLib.GError:
            pass
    return found


def focused(app):
    """What has the keyboard."""
    return next((n for n in walk(app.tree) if n.get_state_set().contains(Atspi.StateType.FOCUSED)), None)


def moves_tabs(app):
    """A tab goes to a window of its own, and the windows come together."""
    move, merge, _ = ROWS[app.name]
    check(f"Desk {app.name}: a tab alone in its window cannot leave it ({move})", not app.enabled("move-tab"))
    check(f"and one window has none to merge ({merge})", not app.enabled("merge-windows"))
    app.act("duplicate")
    wait_for("a second document", lambda: app.enabled("move-tab"))
    app.act("move-tab")
    wait_for("a second window", lambda: len(frames(app.tree)) == 2)
    check(f"Desk {app.name}: Move Tab to New Window gives the tab a window ({move})", not app.enabled("move-tab"))
    wait_for("the command to come on", lambda: app.enabled("merge-windows"))
    app.act("merge-windows")
    wait_for("one window", lambda: len(frames(app.tree)) == 1)
    wait_for("both tabs", lambda: app.enabled("move-tab"))
    check(f"Desk {app.name}: Merge All Windows brings the tabs together ({merge})", not app.enabled("merge-windows"))


def steps_inspector_tabs(app, tabs):
    """Ctrl+` and Ctrl+Alt+Page Down show the next tab of the Inspector."""
    rows = ROWS[app.name][2]
    shown = lambda: [n for n in inspector_tabs(app) if n in tabs]  # noqa: E731
    wait_for("the first tab of the Inspector", lambda: shown() == [tabs[0]])
    app.focus()
    press("ctrl+grave")
    wait_for("the next tab", lambda: shown() == [tabs[1]])
    press("ctrl+alt+Page_Up")
    wait_for("the tab before", lambda: shown() == [tabs[0]])
    press("ctrl+alt+Page_Up")
    wait_for("round to the last tab", lambda: shown() == [tabs[-1]])
    press("ctrl+alt+Page_Down")
    wait_for("round to the first tab", lambda: shown() == [tabs[0]])
    app.act("inspector")
    wait_for("the Inspector to hide", lambda: not app.enabled("next-inspector-tab"))
    app.act("inspector")
    wait_for("the Inspector", lambda: app.enabled("next-inspector-tab"))
    check(f"Desk {app.name}: keys show the next and the previous tab of the Inspector ({rows})", True)


def place(app, name):
    """The page or the slide in sight, which the field called `name` says
    as it opens."""
    app.act("go-to")
    field = wait_for(name, lambda: next(
        (n for n in walk(app.tree) if n.get_name() == name and n.get_role() == Atspi.Role.TEXT
         and n.get_state_set().contains(Atspi.StateType.SHOWING)), None))
    said = Atspi.Text.get_text(field, 0, -1)
    press("Escape")
    press("Escape")
    wait_for("the menu to close", lambda: app.shown(name) is None)
    return int(said)


def zoom(app):
    """The zoom, in percent, that the button over the document says."""
    return next(int(n[:-1]) for n in app.names() if n.endswith("%") and n[:-1].isdigit())


def writer():
    """Go to Page and the page thumbnails of Desk Writer."""
    with App("Writer") as app:
        start_blank("Writer")
        wait_for("the document", lambda: app.enabled("insert-page-break"))
        steps_inspector_tabs(app, ["Style", "Layout", "More"])
        check("Go to Page is off in a document of one page (PS-1322)", not app.enabled("go-to"))
        app.act("insert-page-break")
        app.act("insert-page-break")
        wait_for("a document of three pages", lambda: app.enabled("go-to"))
        app.focus()
        press("ctrl+shift+j")
        wait_for("the field of Go to Page", lambda: app.shown("Go to Page"))
        type_text("1")
        press("Return")
        wait_for("the menu to close", lambda: app.shown("Go to Page") is None)
        wait_for("the first page", lambda: place(app, "Go to Page") == 1)
        check("Ctrl+Shift+J asks for the page and goes to it (PS-0328, PS-0796)", True)
        press("ctrl+shift+p")
        wait_for("the page thumbnails", lambda: app.state("thumbnails") == "true")
        wait_for("the thumbnail of each page", lambda: app.shown("Page 3"))
        check("Ctrl+Shift+P shows the page thumbnails (PS-0307)", True)
        app.act("insert-shape", "rectangle")
        wait_for("the shape", lambda: app.enabled("align-objects"))
        before = zoom(app)
        press("ctrl+shift+0")
        wait_for("the zoom to change", lambda: zoom(app) != before)
        check("Ctrl+Shift+0 zooms to the selection (PS-0334, PS-0752)", zoom(app) > before)
        app.act("insert-shape", "oval")
        wait_for("the shape in front", lambda: app.enabled("send-to-back") and not app.enabled("bring-to-front"))
        press("ctrl+shift+bracketleft")
        wait_for("the shape at the back", lambda: app.enabled("bring-to-front") and not app.enabled("send-to-back"))
        press("ctrl+shift+bracketright")
        wait_for("the shape in front again", lambda: app.enabled("send-to-back") and not app.enabled("bring-to-front"))
        check("Ctrl+Shift+] and Ctrl+Shift+[ bring to front and send to back (PS-0896)", True)
        moves_tabs(app)


def page_layout():
    """A document of page layout, and the way back to one of text."""
    with App("Writer") as app:
        start_blank("Writer")
        wait_for("the document", lambda: app.enabled("insert-page-break"))
        ruler = ("Ruler", "Vertical Ruler")
        check("in a document of one page Previous and Next Page are off (PS-1318)", not app.enabled("navigate"))
        check("Zoom to Selection is off with nothing selected (PS-1323)", not app.enabled("zoom-to-selection"))
        app.act("navigate-by", "section")
        check("and Previous and Next Section are on", app.enabled("navigate"))
        app.act("navigate-by", "page")
        app.act("insert-shape", "rectangle")
        wait_for("the shape", lambda: app.enabled("align-objects"))
        check("with an object selected Page Break is off and Add Page on (PS-1788)",
              not app.enabled("insert-page-break") and app.enabled("add-page"))
        app.act("deselect-all")
        wait_for("the text", lambda: app.enabled("insert-page-break"))
        app.act("add-page")
        wait_for("a second page", lambda: app.enabled("navigate"))
        check("Add Page adds a page, and Next Page turns on", True)
        wait_for("the pane of the text", lambda: "Layout" in inspector_tabs(app) or app.shown("Layout"))
        check("a document of text has the horizontal ruler alone",
              app.shown(ruler[0]) and not app.shown(ruler[1]))
        app.act("new-from-template", "layout")
        wait_for("the document of page layout", lambda: app.enabled("convert-to-word-processing"))
        wait_for("the pane of the page", lambda: app.shown("Page Number Format"))
        names = app.names()
        check("with nothing selected the pane has the controls of the page (PS-0415, PS-2539)",
              "Page" in names and not names & {"Style", "Family"})
        check("and none of a section (PS-2549)", not names & {
            "New Section", "Section Starts On", "Hide on First Page", "Different First Page",
            "Different Left and Right Pages"})
        level = next(n for n in walk(app.tree) if n.get_name() == "Document" and n.get_role() == Atspi.Role.RADIO_BUTTON
                     and n.get_state_set().contains(Atspi.StateType.SHOWING))
        level.do_action(0)
        wait_for("the Document level", lambda: app.shown("Document Body"))
        names = app.names()
        check("the Document level has no sections, bookmarks and notes (PS-2558)",
              "Info" in names and not names & {"Section", "Bookmarks", "Footnotes and Endnotes"})
        check("both rulers show (PS-2538)", app.shown(ruler[0]) and app.shown(ruler[1]))
        check("Page Break is off, as a page has no text to break, and Add Page on (PS-2462)",
              not app.enabled("insert-page-break") and app.enabled("add-page"))
        check("Reapply Page Template is off on a page as its template made it (PS-2505)",
              not app.enabled("reapply-page-template"))
        app.act("insert-shape", "line")
        wait_for("the line", lambda: app.enabled("align-objects"))
        level = next(n for n in walk(app.tree) if n.get_name() == "Format" and n.get_role() == Atspi.Role.RADIO_BUTTON
                     and n.get_state_set().contains(Atspi.StateType.SHOWING))
        level.do_action(0)
        wait_for("the tabs of the line", lambda: app.shown("Arrange"))
        names = app.names()
        check("a line has the tabs Style and Arrange, and no Text (PS-0476)", "Style" in names and "Text" not in names)
        app.act("insert-chart-kind", "column")
        wait_for("the tabs of the chart", lambda: app.shown("Series"))
        app.act("select-all")
        wait_for("the pane of objects of different kinds", lambda: app.shown("Series") is None)
        names = app.names()
        check("objects of different kinds have Arrange alone (PS-3190)",
              "Arrange" in names and not names & {"Axis", "Style"})
        check("the alignment of the text is off (PS-2685)", not app.enabled("align"))
        check("Convert to Page Layout is off in it", not app.enabled("convert-to-page-layout"))
        app.act("convert-to-word-processing")
        wait_for("a document of text", lambda: app.enabled("convert-to-page-layout"))
        wait_for("one ruler", lambda: not app.shown(ruler[1]))
        check("Convert to Word Processing makes it a document of text (PS-2454)",
              not app.enabled("convert-to-word-processing"))
        app.act("insert-text-box")
        press("Escape")
        wait_for("the text box", lambda: app.enabled("start-thread"))
        app.act("next-inspector-tab")
        wait_for("the Text tab", lambda: "Text" in inspector_tabs(app))
        app.act("start-thread")
        wait_for("the Style tab", lambda: "Style" in inspector_tabs(app))
        check("starting a thread shows the Style tab of the box (PS-3247)", app.enabled("remove-from-thread"))


def fonts_and_news():
    """The Fonts popover and the About dialog of Desk Writer."""
    with App("Writer", env={"LANG": "pt_BR.UTF-8", "LANGUAGE": "en"}) as app:
        start_blank("Writer")
        wait_for("the document", lambda: app.enabled("insert-page-break"))
        app.act("fonts")
        wait_for("the Fonts popover", lambda: app.shown("Collection"))
        names = app.names()
        check("the collections of the panel of Pages that are not lists of Apple (PS-2031)",
              names >= {"All Fonts", "Portuguese", "Favorites", "Recently Used", "Fixed Width"})
        # By the keyboard alone: Tab from list to list, and the search in
        # front of the families.
        for _ in range(8):
            if focused(app) and focused(app).get_name() == "Search Fonts":
                break
            press("Tab")
        type_text("Liberation Mono")
        wait_for("one family", lambda: app.shown("Liberation Serif") is None)
        press("Tab")
        wait_for("the list", lambda: focused(app).get_name() == "Liberation Mono")
        press("space")
        press("Escape")
        wait_for("the popover to close", lambda: app.shown("Collection") is None)
        wait_for("the family in the Inspector", lambda: any("Liberation Mono" in n for n in app.names()))
        check("a family of the list is given to the text (PS-2033)", True)
        subprocess.run(
            [
                "gdbus", "call", "--session", "--dest", "br.com.brahm.Desk.Writer",
                "--object-path", "/br/com/brahm/Desk/Writer",
                "--method", "org.gtk.Actions.Activate", "about", "[]", "{}",
            ],
            check=True, capture_output=True,
        )
        wait_for("the About dialog", lambda: app.shown("What’s New"))
        check("the About dialog says what is new (PS-0350)", True)


def slides():
    """The keys of the slides, the Document level and the commands of
    Desk Slides."""
    with App("Slides") as app:
        start_blank("Slides")
        wait_for("the first slide", lambda: app.shown("Slide 1"))
        app.focus()
        press("ctrl+m")
        press("ctrl+m")
        wait_for("three slides", lambda: app.shown("Slide 3"))

        for key, wanted, row in (
            ("Page_Up", 2, "KS-1075"),
            ("Home", 1, "KS-1076"),
            ("Page_Down", 2, "KS-1074"),
            ("End", 3, "KS-1077"),
        ):
            press(key)
            wait_for(f"slide {wanted} after {key}", lambda: place(app, "Go to Slide") == wanted)
            check(f"{key} shows slide {wanted} ({row})", True)
        press("ctrl+shift+j")
        wait_for("the field of Go to Slide", lambda: app.shown("Go to Slide"))
        type_text("2")
        press("Return")
        wait_for("the menu to close", lambda: app.shown("Go to Slide") is None)
        wait_for("the second slide", lambda: place(app, "Go to Slide") == 2)
        check("Ctrl+Shift+J asks for the slide and goes to it (KS-0124, KS-1078)", True)
        notes = app.state("presenter-notes")
        press("ctrl+shift+p")
        wait_for("the notes to change", lambda: app.state("presenter-notes") != notes)
        check("Ctrl+Shift+P shows and hides the presenter notes (KS-0213)", True)
        app.act("zoom", "4")
        wait_for("a zoom of 400%", lambda: zoom(app) == 400)
        press("ctrl+alt+0")
        wait_for("the slide to fit", lambda: zoom(app) < 400)
        check("Ctrl+Alt+0 fits the slide in the window (KS-0235, KS-1033)", True)
        app.act("insert-shape", "rectangle")
        wait_for("the shape", lambda: app.enabled("align-objects"))
        before = zoom(app)
        press("ctrl+shift+0")
        wait_for("the zoom to change", lambda: zoom(app) != before)
        check("Ctrl+Shift+0 zooms to the selection (KS-0237, KS-1031)", zoom(app) > before)
        steps_inspector_tabs(app, ["Style", "Text", "Arrange"])

        level = next(n for n in walk(app.tree) if n.get_name() == "Document" and n.get_role() == Atspi.Role.RADIO_BUTTON)
        level.do_action(0)
        wait_for("the page of the Document level", lambda: app.shown("No Document Settings Yet"))
        wait_for("a level with no tabs", lambda: not app.enabled("next-inspector-tab"))
        check("a level of the Inspector with no other tab turns the two commands off (PS-1313, PS-1314)",
              not app.enabled("previous-inspector-tab"))
        names = app.names()
        check("the Document level shows nothing of a document of text (KS-0210, KS-0612)",
              not names & {"Top Margin", "Headers", "Section", "Bookmarks", "Mail Merge"})
        app.act("command-search")
        wait_for("the commands", lambda: app.shown("Commands") and app.shown("Light Table"))
        listed = {n.get_name() for n in walk(app.tree) if n.get_role() == Atspi.Role.LABEL}
        check("Search Commands has the commands of a presentation", "Light Table" in listed)
        writers = {"Move Object to Section Layout", "Move to Page", "Make Layout Objects Selectable", "Around",
                   "Add Linked Text Box", "Save a Copy as Final…", "Screen View",
                   "Show invisibles (breaks and spaces)", "Fit Width", "Two Pages"} & listed
        check(f"and none of a document of text (KS-0276): {writers}", not writers)
        press("Escape")
        wait_for("the dialog to close", lambda: app.shown("Commands") is None)
        moves_tabs(app)


def tables():
    """The windows of Desk Tables."""
    with App("Tables") as app:
        start_blank("Tables")
        wait_for("the sheet", lambda: app.shown("Sheet 1"))
        steps_inspector_tabs(app, ["Table", "Cell", "Text", "Arrange"])
        before = zoom(app)
        app.focus()
        press("ctrl+shift+0")
        wait_for("the zoom to change", lambda: zoom(app) != before)
        check(f"Ctrl+Shift+0 zooms to the selection: {before}% to {zoom(app)}% (NS-0261, NS-1408)", True)
        moves_tabs(app)


def main():
    writer()
    page_layout()
    fonts_and_news()
    slides()
    tables()
    print("The windows of the three apps work.")


if __name__ == "__main__":
    main()

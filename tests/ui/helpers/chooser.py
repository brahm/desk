# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Starts a document from the template chooser of an app that has just
opened, for the tests that are about the document (SF-13 AC-12)."""

import subprocess
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402


def start_blank(app):
    """Starts a document from Blank in the first window of `app`, as
    "Slides", once its actions are on the session bus."""
    deadline = time.monotonic() + 20
    while True:
        started = subprocess.run(
            [
                "gdbus", "call", "--session", "--dest", f"br.com.brahm.Desk.{app}",
                "--object-path", f"/br/com/brahm/Desk/{app}/window/1",
                "--method", "org.gtk.Actions.Activate", "new-from-template", "[<'blank'>]", "{}",
            ],
            capture_output=True,
            text=True,
        )
        if started.returncode == 0:
            time.sleep(1)
            return
        if time.monotonic() > deadline:
            raise RuntimeError(started.stderr)
        time.sleep(0.2)


def press_card(nodes, name):
    """Presses the card called `name` that shows among the `nodes` of an
    app: the box around the card has its name too, and nothing to press."""
    card = next(
        n for n in nodes
        if n.get_name() == name
        and n.get_n_actions() > 0
        and n.get_state_set().contains(Atspi.StateType.SHOWING)
    )
    card.do_action(0)

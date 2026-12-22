# B-128, B-152: what the windows still lack

Part 13 of [phase C1](../phases/C1.md): the commands and the keys of the
window that the surveys of Pages, Numbers and Keynote 16.0 found missing.
They are shared, so each is built once for the three apps (rule 34).

## Goal

A user of iWork finds in Desk each command of the View and Window menus
that works on documents, tabs and panes, by name in Search Commands and by
a key where iWork gives it one.

## Acceptance criteria

Windows and tabs, in the three apps:

- AC-1. Move Tab to New Window takes the tab to a window of its own, of
  the size of the one it leaves. It is off when the tab is alone in its
  window. A tab dragged out of the tab bar does the same.
- AC-2. Merge All Windows brings the tabs of the other windows to the one
  in front, after its own. It is off with one window. A window that shows
  a dialog keeps its tabs, as the dialog waits for an answer.
- AC-3. The context menu of a tab has the two commands and Close. They act
  on the tab clicked, which may not be the one in sight.

The Inspector:

- AC-4. The next and the previous tab of the level in sight come with a
  key, and go around at the ends. The commands are off while the Inspector
  is hidden.
- AC-5. The Document level of Desk Slides shows nothing of a document of
  text. Until the phases of its controls it says what it will hold.

Going to a place:

- AC-6. Go to Page, and Go to Slide in Desk Slides, open the field of the
  View menu with the page in sight, ready to be typed over. They are off
  with one page. The keyboard goes back to the document when the menu
  closes.
- AC-7. On slides and in a page layout document, with no text being
  edited, Page Up and Page Down go to the page before and the next one,
  and Home and End to the first and the last. An object selected is let
  go.

Keys and names:

- AC-8. Zoom to Selection, Fit Slide, Page Thumbnails and Presenter Notes
  have keys (D-102).
- AC-9. Search Commands of Desk Slides lists no command that only a
  document of text has, and those commands have no key there.
- AC-10. No command has a key of Shift and a symbol, which the keyboard
  never sends (L-009).

## Out of this item

- The document of page layout, the Fonts dialog and the dialogs: the next
  piece of part 13 (B-128).
- Define as Text Placeholder and Define as Media Placeholder: with the
  objects, in C2 (B-124).
- Zoom to Selection off with nothing selected (B-135).

## How it is checked

- `tests/ui/windows.py` runs AC-1, AC-2 and AC-4 to AC-9 in the apps.
- Unit tests of `desk-ui` check the drag and the menu of AC-3, AC-4, AC-9
  and AC-10.
- The drag itself with a pointer waits for the Mac or the beta: no window
  manager runs under the tests.

## Assumptions

- D-102, assumed: the keys, the place of the two window commands, and what
  the Document level of Desk Slides says until its phases.

## Questions for the maker

None.

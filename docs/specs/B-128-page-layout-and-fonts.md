# B-128: the page layout document, the fonts and what is new

The second piece of part 13 of [phase C1](../phases/C1.md): the rows that
the survey of Pages 16.0 left open in the window of Desk Writer after
[the commands of the window](B-128-window-commands.md).

## Goal

A document of page layout shows the controls that it has a use for, and
none of a document of text. The Fonts popover shows the fonts as they are.

## Acceptance criteria

The page layout document:

- AC-1. With nothing selected, the Format level has the title Page, with
  the page template, the fill and the page numbers of the page in sight.
  It has no controls of text.
- AC-2. The Document level has the tabs Document and Info. It has no
  sections, bookmarks, notes and table of contents. The tabs come back
  when the document becomes one of text.
- AC-3. A page has no New Section, no page to start on, and no first,
  left and right pages of its own.
- AC-4. Both rulers show while Show Ruler is on, also after Convert to
  Page Layout and after its undo.
- AC-5. The Main Menu has Convert to Word Processing, in the place of
  Convert to Page Layout. It converts at once, as the switch Document
  Body does, and Undo takes it back.

Objects:

- AC-6. A line has the title Line and the tabs Style and Arrange.

The Fonts popover, in the three apps:

- AC-7. Each family is written in its own font, with its name in a
  tooltip, as a font of symbols writes it in symbols.
- AC-8. The collections are All Fonts, the language of the system,
  Favorites, Recently Used and Fixed Width. The one of the language has
  the families that write it, and is absent when the system names none.
- AC-9. Manage Fonts… opens Fonts, the app of GNOME, where it is
  installed. The button is absent where it is not, as in the Flatpak.
- AC-10. Tab goes from list to list, and the arrows go through a list.
  The search has a name for a screen reader.

What is new:

- AC-11. The About dialog of Desk Writer has What's New, with the newest
  release of its AppStream metadata.

## Out of this item

- The rest of the page templates: the thumbnails of the menu, the header
  and the footer of one page, and the pane of a template (B-127, W7).
- What's New of the other two apps: B-154 in S5 for Desk Slides, and
  B-138 in T3 for Desk Tables.

## How it is checked

- `tests/ui/windows.py` runs AC-1 to AC-8, AC-10 and AC-11 in Desk Writer.
- Unit tests of `desk-ui`: `int_03_a_page_layout_document_has_the_controls_of_a_page`,
  `int_15_a_collection_has_the_families_of_a_language` and
  `int_23_what_is_new_is_the_newest_release_of_the_metadata`.
- AC-9 waits for a desktop that has the Fonts app: the environment of the
  tests does not.

## Assumptions

- D-103, assumed: what stays different from Pages, by the approved mockups
  and the rules of GNOME.

## Questions for the maker

None.

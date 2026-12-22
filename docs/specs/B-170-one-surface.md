# B-170, B-263, B-222: one surface on the canvas

Part 2 of [phase C2](../phases/C2.md). The canvas shows one page list, one
slide or one sheet, as the container of the document says, and no shared
code asks which app is running (D-058, D-059). It is built in three pull
requests: the slide, the sheet in the shared editor, and Desk Tables on it.

## Goal

Desk Slides shows the slide chosen, and no other, as Keynote 16.0 does.
What acts on "the slide" then acts on the one the person sees. Desk Tables
shows a sheet with the same canvas and the same editor, so that every
object, command and pane of the other apps works on it (part 3 of C2).

## Acceptance criteria

One slide at a time (B-263):

- AC-1. The canvas of a presentation shows one slide, in the middle of the
  view when it is smaller than the view. The other slides are not drawn
  and take no click.
- AC-2. Previous, Next, First and Last Slide, Page Up, Page Down, Home,
  End, Go to Slide, the outline, the light table and a click in the
  navigator show their slide, at every zoom. Last Slide shows the last
  slide when two would fit in the view.
- AC-3. Skip Slide, the presenter notes, the Slide tab, Insert and Paste
  act on the slide shown.
- AC-4. The scroll wheel moves the slide shown when it is larger than the
  view, and never goes to another slide.
- AC-5. The navigator marks the slide shown with the frame of mockup
  `slides/50-sidebar-navigator`, and scrolls to it. A screen reader finds
  a list whose item for that slide is selected. With several slides
  chosen, the frames stay on all of them while the slide shown is one of
  them.
- AC-6. A new slide, a copy, a pasted slide and a moved slide are shown.
  After Delete, the slide that took the place of the deleted one is
  shown, or the last one.
- AC-7. Undo and Redo show the slide that they changed.
- AC-8. An object or a text selected on another slide, by Find for
  example, shows its slide.
- AC-9. A document of pages behaves as today.

The zoom (B-222):

- AC-10. With Fit Page, Fit Slide or Fit Width, a window made narrower or
  lower has the zoom of its new size, and the slide stays in the middle.
  That zoom goes below 25%, the smallest of the zoom menu, when the slide
  needs it (D-111).
- AC-11. The zoom floats over the slide, above the presenter notes, as
  every mockup of Desk Slides draws it.

The sheet in the shared editor (B-170):

- AC-12. The canvas of a spreadsheet shows one sheet, white up to the
  edges of the view. What is on it starts at the top left, with the room
  that the reference tabs take. The other sheets are not drawn and take no
  click.
- AC-13. A sheet is as large as what is on it. An object moved past its
  right or lower edge makes it grow, and the view scrolls to all of it.
- AC-14. A new object, a table, a chart and what is pasted go on the sheet
  shown: in the middle of the part in sight, and never past the top or the
  left of the sheet. An object selected on another sheet shows its sheet.
- AC-15. Undo and Redo show the sheet that they changed.

Desk Tables on the shared editor (B-170):

- AC-16. The tables and the charts of a sheet are drawn with the text, the
  formats and the style that the document gives them, by the code that
  draws them in Desk Writer.
- AC-17. A click selects a cell, and Shift and a click a range. The
  arrows, Tab and Return move the cell in focus, Shift and the arrows make
  a range, and Escape selects the table and then nothing. A command that a
  phase has not built yet stays off.
- AC-18. The table whose cells are selected shows its reference tabs, the
  letters of its columns and the numbers of its rows, with those of the
  range lit (NTAB-07).
- AC-19. The formula bar, the sidebar, the Inspector and the count of the
  cells follow the selection, as they do today.
- AC-20. A screen reader hears the name of the sheet, and the name and the
  size of the table selected.
- AC-21. `crates/desk-tables` has no canvas of its own.
- AC-22. The window has the document and the editor of a spreadsheet, as of
  the other documents. Desk Tables gives it the bars around the canvas, the
  pages of the sidebar and the panes that only a sheet has, and no document
  (D-081).
- AC-23. A spreadsheet opens at the Default Zoom of the preferences, as in
  Numbers, and at 100% when that is Automatic, since a sheet has no width
  to fit.

The objects on a sheet (B-234):

- AC-24. The six object buttons of the header bar are those of the other
  two apps, with the popovers of mockups `tables/62` to `tables/65`, and
  put their object on the sheet in view. Comment is off until comments
  come to the cells (T092, phase C3).
- AC-25. Insert has the entries of mockup `tables/61-menu-insert`, and in
  a narrow window those of `tables/95-narrow-360-insert`. Web Video, which
  both draw, stays out as an online service (D-004).
- AC-26. The Format pane is that of the other two apps, by what is
  selected: a table and its cells, a chart, a shape, text, an image and
  the other kinds. The Data and Sheet levels stay those of Desk Tables.
- AC-27. The context menu follows what is selected: cells, objects, text,
  or nothing, where the menu of the sheet comes after Paste and Select
  All. With cells selected it is that of the cells, in the three apps.
- AC-28. Cut, Copy, Paste, Duplicate, Delete, Select All, the order, the
  alignment and the groups work on the objects of a sheet with the keys of
  the other apps. Select All takes the objects of the sheet or of the
  slide in view, and no other.
- AC-29. A command that a sheet has no use for, or that comes in a later
  phase, is off in the menus and does nothing by its key.
- AC-30. A table pasted, copied or renamed on a sheet has a name that no
  other table of the sheet has.
- AC-31. A screen reader hears the object that was just inserted, pasted
  or deleted, and not the one selected before.
- AC-32. Every kind of object on a sheet or on a slide comes back from its
  file as it was: a shape, an image, a movie, a sound, a 3D object, an
  equation, a gallery and a drawing, with the marks of a placeholder.
- AC-33. The text of a box or a shape on a sheet is typed and formatted as
  on a page, with the settings of Auto-Correction: smart quotes and dashes,
  fractions, suffixes, links and the table of replacements.
- AC-34. A drag on a sheet shows its place in the ruler units, and the
  guides in their color, as the settings of the Rulers page say.
- AC-35. Define as Text Placeholder is on for a text box, and for the text
  of a shape while it is typed. Define as Media Placeholder is on for
  images, movies and sounds. Their keys are Ctrl+Shift+Alt+T and
  Ctrl+Shift+Alt+I, and each takes its mark away when used again (B-254).
- AC-36. The Media button opens the Media Browser in Desk Tables, and what
  is chosen goes on the sheet, selected and with the focus of the keyboard
  (B-036).
- AC-37. A 3D object and a freehand drawing work on a sheet and on a slide
  as on a page.

## Out of this item

- The kinds of lines and of connection lines (B-124) are part 5 of C2, and
  the rest of each object pane is in parts 4 to 9.
- A word of the body as a text placeholder, which Pages 16.0 has, is phase
  W7 (B-275).
- The rows of the keyboard in the navigator (Up, Down, Return, Tab) are
  phase S1 (KS-1295 to KS-1307).
- The masters in the navigator are phase S1 (D-071).

## How it is checked

- AC-1, AC-4, AC-6, AC-7, AC-8 and AC-9: the unit tests of
  `editing/slides.rs`. AC-4 holds because the area is as tall as one slide.
- AC-2, AC-3, AC-5, AC-6, AC-7 and AC-10: `tests/ui/slides.py`, at the
  zoom in which three slides fit.
- AC-12 to AC-15: the unit tests of `editing/sheets.rs`,
  `t172_a_sheet_is_as_large_as_what_is_on_it` in the layout, and
  `t172_a_sheet_starts_at_the_corner_of_the_area`.
- AC-16, AC-17, AC-19 and AC-20: `tests/ui/tables.py`, which types a
  number and a formula, moves over the cells, takes changes back and reads
  what a screen reader hears.
- AC-18: `ntab_07_the_bars_are_over_and_beside_the_cells`, and a capture
  of the window beside mockup `tables/01-window`.
- AC-21: `crates/desk-tables/src/canvas.rs` is gone.
- AC-22: the three apps pass the same tests of files, windows and tabs
  (`tests/ui/files.py`, `tests/ui/windows.py`).
- AC-23: `tests/ui/tables.py`.
- AC-24, AC-26, AC-28 and AC-31: `tests/ui/tables.py`, which puts a shape,
  a text box and a chart on a sheet, reads their panes, and copies,
  pastes, duplicates and deletes them. The panes and the popovers were
  read beside the mockups.
- AC-25: a capture beside mockup `tables/61-menu-insert`, and
  `gnm_09_the_menus_with_what_tables_adds_have_keys_of_their_own`.
- AC-27: `b168_ac13_each_kind_of_selection_has_its_context_menu`, and
  captures of the menus of cells, of a shape and of the sheet.
- AC-28, Select All: the unit tests `select_all_takes` of
  `editing/sheets.rs` and `editing/slides.rs`.
- AC-29: `t172_the_commands_a_sheet_lacks_are_off`.
- AC-30: `ntab_09_a_copy_of_a_table_takes_a_free_name` in the model.
- AC-32: `t163_t164_every_kind_of_object_comes_back_on_a_sheet_and_on_a_slide`
  in the filters.
- AC-33 and AC-34: the unit tests of `editing/sheets.rs`, and
  `t140_the_text_of_a_box_on_a_sheet_is_formatted_and_kept` in the model.
- AC-35: the unit tests of `commands.rs` and `editing/page_templates.rs`,
  and `tests/ui/tables.py`.
- AC-36: `tests/ui/tables.py`.
- AC-37: the unit tests of `editing/drawing.rs` and `editing/model3d.rs`,
  which run on a page, a sheet and a slide.
- AC-5 and AC-11: a capture of the window beside mockup
  `slides/50-sidebar-navigator`.

## Assumptions

- A zoom that fits the window goes down to 5% (D-111). Keynote gives no
  limit in its menu, and a slide of 1920 by 1080 points at 25% is wider
  than a window of 640 pixels.
- What the criteria leave open in a sheet (D-113). A cell takes what is
  typed now, though phase C4 builds the rest of the cells. The first cell
  of a range is clear and the others are tinted. A press on the reference
  tabs selects the table whole until C4 makes it select the row or the
  column. Undo brings back the cells that were selected.

## Questions for the maker

None.

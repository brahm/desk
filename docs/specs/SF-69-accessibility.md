# SF-69: the objects for a screen reader and the keyboard

Part 10 of [phase C2](../phases/C2.md). GNM-04, NGNM-04 and KGNM-04 of the
matrices ask that objects appear in the accessibility tree, with their role,
name and description. W163, T185 and S185 are its rows of the inventory.

## Goal

Someone who does not see the page, or does not use a pointer, finds every
object of a page, a sheet or a slide, knows what it is, and selects it.

## Acceptance criteria

- AC-1. Each object of the pages in sight is in the accessibility tree, from
  the first page to the last and from back to front. The objects of a group
  are inside it, and those in the text of a box or a cell are inside the
  object that has the text. The tree has at most 1,000 objects at a time.
- AC-2. A table has the role of a table, a group and a text box that of a
  group, and any other object that of an image. The name of a table is its own
  name, and that of another object its kind. The description of a table is its
  number of rows and columns, and that of a chart its title and its series.
  Any other object is described by the text that the user gave it. Without
  one, a box or a shape is described by its text, and an equation by what was
  typed.
- AC-3. The place of an object in the tree is its place on the screen, also
  after a change of zoom or a scroll.
- AC-4. An object that did not change keeps its node, so that the screen
  reader stays on it. The tree follows a change within a quarter of a second,
  and typing does not wait for it.
- AC-5. The action `object.select` of an object leaves the text, selects the
  object and scrolls to it. An object in a locked group selects the group, and
  one in the text of another object selects that object. An object that a
  press does not select, as one behind the text, is read and not selected.
- AC-6. Select the next object (Shift+F4, and in Search Commands) leaves the
  text for the first object from the page of the cursor on, or goes to the
  one after the selected object. On a slide or in a page layout, Tab and
  Shift+Tab do it too when nothing is selected. On a sheet with nothing
  selected Tab still goes to the window.
- AC-7. Return on a selected group goes to the first of its objects, and
  Ctrl+Return goes back to the group. A locked group is not entered.

## Out of this item

- The cells of a table as nodes of the tree: T185, in T5. The selected cell is
  said as it was, with its name and its value.
- The presenter notes and a presentation that plays: S185, in S5.

## How it is checked

- `sf_69_` tests of `crates/desk-ui/src/editing/proxies.rs`, on a page, in a
  page layout, on a sheet and on a slide.
- `objects_on_the_canvas` of `tests/ui/rows.py`, which reads the tree of the
  three apps as a screen reader does.

## Assumptions

D-143, assumed: Shift+F4, Tab with nothing selected, and Return on a group.

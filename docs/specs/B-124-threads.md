# B-124: the threads of linked text boxes

Part 11 of [phase C2](../phases/C2.md). The rows PS-2581 to PS-2589 and
PS-3244 to PS-3250 of the survey say what Pages 16.0 does. The mockups 247
and 268 of [docs/mockups](../mockups/README.md) draw it (OBJ-15, PXV-13,
W091).

## Goal

The page tells which text boxes share a text, in which order, and when that
text does not fit.

## Acceptance criteria

- AC-1. While a text box is selected, a box in a thread has its place in the
  thread at its top left corner, in the color of the thread. That of the
  selected box also has an arrow. The first thread is green.
- AC-2. The other boxes of the thread of the selected one have a thin outline
  of the same color.
- AC-3. A selected text box in no thread has an empty circle above the middle
  of its top edge, and no other box has one. A click on it puts a new box at
  the end of the thread that changed last. When none changed since the
  document opened, the box goes in the last thread, or starts the first one.
  A box that has text starts a thread of its own. The Inspector goes from the
  Text tab to the Style tab.
- AC-4. The word that a new text box is made with does not go in the thread.
- AC-5. A click on the mark of the selected box opens a menu. It has the
  threads by their first words, with the current one checked, and New Thread.
  Then come Layout Order, Select All Text Boxes in the Thread and Remove from
  the Thread. The commands are in Search Commands too.
- AC-6. Layout Order has the places of the thread, with the current one
  checked. A choice moves the box to that place, and the text stays in the
  order it had.
- AC-7. A square with a plus sign is on the bottom edge of an object whose
  text does not fit, whatever is selected (OBJ-12).
- AC-8. A drag from the mark of the selected box resizes the box when it
  starts at the corner, and moves it otherwise, so that the eight handles
  work.
- AC-9. A sheet and a slide have no threads, as in Numbers and Keynote.
- AC-10. The context menu of a box in a thread has Select All Text Boxes in
  the Thread.
- AC-11. A locked text box stays in its thread, and has no empty circle.
- AC-12. No line joins the boxes of a thread. Show Connection Lines, which
  Pages '09 has, shows one from each box to the next (VMI-03).

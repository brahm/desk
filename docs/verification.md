# Verification

What Desk checks its work against, where, and how it records the
result. "It looks right" is not a check.

## The references

| Reference | Used for | Where it runs |
| --- | --- | --- |
| Pages, Numbers and Keynote 16.0 (the current iWork, D-045; 15.4 until 2026-12-15) | Behaviour, layout, interface tests and the parity documents of every feature the two versions share (D-001, D-020) | The owner's Mac (`AMACL253W9RM6`), by controlling its screen |
| iWork '09 (9.3) | The features only iWork '09 has, kept by D-002 and D-003, and their parity documents | The Lion virtual machine with screen capture, built for this |
| OpenDocument 1.3 | What Desk writes, against the schemas; every `desk:` extension is defined in [odf-extensions.md](odf-extensions.md) | CI (`ci/validate-odf.sh`, `ci/check-extensions.py`) |
| The GNOME HIG and Libadwaita | The window and its components, where GNOME and iWork differ (D-022) | By reading, and the UI tests through the accessibility tree (`ci/ui-test.sh`) |

When two references disagree, the decisions say which one wins: GNOME over
iWork for the interface and shortcuts (D-022), 16.0 over '09 where both
have the feature (D-001).

The project extracts nothing from Apple software, and no template, font,
image or format definition of Apple enters the repository (D-011). The
reference cases are documents the project makes on these machines.

## Reference cases

A reference case is an input made with, or taken from, the reference, plus
the output the reference gives. Name each case after the inventory row it
checks, so that a failing test points to the row. Keep cases made by the
project; never commit material whose licence forbids it.

## Parity documents

Some items have no test and need a look at the reference: screenshots, or
documents side by side. That comparison is a document of its own. It says
what the check compared, on which version and machine, on which day, what
matched, what did not, and the row it belongs to. It stays with the
reference cases, or the inventory row links to it.
[`corpus/mac-review.tsv`](../corpus/mac-review.tsv) lists the reviews made
on the Mac, and [`corpus/vm-review.tsv`](../corpus/vm-review.tsv) those
made on the Lion virtual machine. The cases and their matrices are in
[corpus](../corpus/README.md).

The survey of Pages 16.0 against Desk Writer is
[`corpus/pages-survey.tsv`](../corpus/pages-survey.tsv). It has one row
for each menu item, control, setting, shortcut and handle of Pages. Each
row says what Desk has for it and how that was checked. It also names
the row of the backlog that owns what is left.

The survey of Numbers 16.0 against Desk Tables is
[`corpus/numbers-survey.tsv`](../corpus/numbers-survey.tsv), made the
same way. It also has one row for each function and for each topic of
the guide of Numbers. Each row names the row of the matrix that has the
feature, or the `NXVI` row that the survey added for it, and the phase
of the roadmap that owns it.

The survey of Keynote 16.0 against Desk Slides is
[`corpus/keynote-survey.tsv`](../corpus/keynote-survey.tsv), made the
same way. It also has one row for each transition, build and action,
for each key of the slideshow and for each topic of the guide of
Keynote. Its `KXVI` rows are what it added to the matrix of Desk Slides.
What only Keynote '09 has comes from the inventory of 14 November on
the Lion virtual machine, and the rows that the inventory did not see on
the screen name the row of the backlog that reads them there.

## Recording the result

The inventory row says how the check of the item went (`note`) and its
status. An item is done only after a check against its reference, when
nothing asks for a second look (`review` is `-`).

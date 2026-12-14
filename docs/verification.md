# Verification

What the work of Desk is checked against, where, and how the
result is recorded. "It looks right" is not a check.

## The references

| Reference | Used for | Where it runs |
| --- | --- | --- |
| Pages, Numbers and Keynote 15.4 (the current iWork) | Behaviour, layout, interface tests and the parity documents of every feature the two versions share (D-001, D-020) | The owner's Mac (`AMACL253W9RM6`), by controlling its screen |
| iWork '09 (9.3) | The features only iWork '09 has, kept by D-002 and D-003, and their parity documents | The Lion virtual machine with screen capture, built for this |
| OpenDocument 1.3 | What Desk writes, against the schemas; every `desk:` extension is defined in [odf-extensions.md](odf-extensions.md) | CI (`ci/validate-odf.sh`, `ci/check-extensions.py`) |
| The GNOME HIG and Libadwaita | The window and its components, where GNOME and iWork differ (D-022) | By reading, and the UI tests through the accessibility tree (`ci/ui-test.sh`) |

When two references disagree, the decisions say which one wins: GNOME over
iWork for the interface and shortcuts (D-022), 15.4 over '09 where both
have the feature (D-001).

Nothing is extracted from Apple software, and no template, font, image or
format definition of Apple enters the repository (D-011): the reference
cases are documents the project makes on these machines.

## Reference cases

A reference case is an input made with, or taken from, the reference, plus
the output the reference gives. Name each case after the inventory row it
checks, so that a failing test points to the row. Keep cases made by the
project; never commit material whose licence forbids it.

## Parity documents

When an item is checked by comparing with a reference by eye (screenshots,
documents side by side), the comparison is a document of its own: what was
compared, on which version and machine, on which day, what matched, what
did not, and the row it belongs to. It is kept with the reference cases or
linked from the inventory row. The reviews made on the Mac are listed in
[`corpus/mac-review.tsv`](../corpus/mac-review.tsv), those made on the
Lion virtual machine in [`corpus/vm-review.tsv`](../corpus/vm-review.tsv),
and the cases and their matrices in [corpus](../corpus/README.md).

## Recording the result

The inventory row says how the item was checked (`note`) and its status.
An item is done only when it was checked against its reference and nothing
asks for a second look (`review` is `-`).

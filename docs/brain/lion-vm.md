# The Lion virtual machine

> iWork '09 runs in a virtual machine with OS X Lion 10.7.5 on the maker's PC. It is the reference for what only iWork '09 has (D-020). Start it so that it writes nothing to its disk, and a reading leaves it as it was.

Tags: reference, iwork-09, lion, vm, numbers, pages
Updated: 2026-12-17

## What we know

- The machine has Pages 4.3, Numbers 2.3 and Keynote 5.3, in English.
  It runs under QEMU on the maker's PC, off when nobody uses it. A
  session on that PC starts it, captures its screen and sends it keys
  and clicks. The scripts are in the folder `desk-vm/lion-ui`, beside
  the repository.
- Started with `QEMU_EXTRA="-snapshot"`, QEMU drops every write when
  the machine is turned off. Test documents, test contacts and the list
  of Open Recent go with it, so nothing has to be removed by hand. The
  reading of 17 December was made this way (B-147).
- Captures and raw notes of a reading stay on that PC, outside the
  repository (D-011). The repository gets what was read, in the survey
  and in the matrix.
- The machine has no printer. The margins that Use Printer Margins
  shows there are those of Any Printer with US Letter.
- On Lion, an iWork '09 app saves its document by itself when another
  app comes to the front. A check that needs an unsaved change, such
  as the refresh of a linked chart, has to look at the change before
  the other app is brought forward.
- A chart copied just after a save made by a script kept a link to a
  copy in the versions store of Lion, and its refresh did nothing. Save
  with Cmd-S on the screen before copying a chart.

## Why it matters

A reading that changes the machine changes the next reading. Starting
it with no writes costs nothing and keeps the reference the same from
one day to the next.

## Related

- [iWork 16.0](iwork-16.md): the other reference, on the Mac.
- [glossary](glossary.md): the two machines.

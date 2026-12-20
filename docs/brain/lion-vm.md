# The Lion virtual machine

> iWork '09 runs in a virtual machine with OS X Lion 10.7.5 on the maker's PC. It is the reference for what only iWork '09 has (D-020). Start it so that it writes nothing to its disk, and a reading leaves it as it was.

Tags: reference, iwork-09, lion, vm, numbers, pages
Updated: 2026-12-20

## What we know

- The machine has Pages 4.3, Numbers 2.3 and Keynote 5.3, in English.
  It runs under QEMU on the maker's PC. A session on that PC starts it,
  captures its screen and sends it keys and clicks. Its files are in
  the folder `desk-vm/lion-ui` of that PC.
- Started with `QEMU_EXTRA="-snapshot"`, QEMU drops every write when
  the machine is turned off. Test documents, test contacts and the list
  of Open Recent go with it, so nothing has to be removed by hand. The
  reading of 17 December was made this way (B-147).
- Captures and raw notes of a reading stay on that PC, outside the
  repository (D-011). The repository gets what was read, in the survey
  and in the matrix.
- A reading is of what the screen shows. It does not open the resources
  of an app, read its classes or settings, or add a file to it to reach
  something hidden (D-011). What no menu, key or control reaches is
  reported as not reachable. The reading of 20 December 2026 added a
  file to Keynote on the VM to open the Import Styles sheet; none of what
  it read that way is in the repository.
- The machine has no printer. The margins that Use Printer Margins
  shows there are those of Any Printer with US Letter.
- On Lion, Numbers 2.3 saves its document by itself when another app
  comes to the front. A check that needs an unsaved change, such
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

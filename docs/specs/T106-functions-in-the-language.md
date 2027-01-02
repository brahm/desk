<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The functions in the language of the interface

The last piece of part 8 of [phase C4](../phases/C4.md). References: the rows
NS-0623 and NS-0735 of the survey of Numbers, "Calculate values using data in
table cells" of the guide of Numbers, and the translations of LibreOffice 26.2,
which the maker chose on 27 December 2026. Rows of the inventory: T104, T106 and
T115. Row of the backlog: B-349.

## Acceptance criteria

### The formula

- AC-1. A formula shows its functions with their names in the language of the
  interface, and TRUE and FALSE too: over the cell, in the formula bar and in
  the message of an error. In a document whose region has a decimal comma, its
  numbers have the comma, a semicolon goes between two arguments, and a
  backslash between the columns of an array.
- AC-2. The cell and the file keep the English names and signs, so a document
  opens in any language. What is shown reads back as the same formula.
- AC-3. A name in the language is read in any case. So are the English name, a
  decimal point, and a comma between two arguments that is not between two
  digits. So is a formula pasted in the cells, and a text that an equals sign
  put before it makes a formula.
- AC-4. The tokens, the function where the cursor is and the arguments to fill
  work with the names and the signs of the language.
- AC-5. The suggestions go by the names in the language, in their order. The
  function that is taken goes in with its name in the language, and the names of
  its arguments are in the language too.
- AC-6. With a decimal comma, a comma typed after a whole number is that of the
  decimals. A semicolon goes on to the next argument.

### The help

- AC-7. The pane, the tooltips and the help over a function have the name, what
  the function gives, its arguments and what each one is in the language. The
  search finds a function by its name in the language, by its English name and by
  what it gives.
- AC-8. The instant calculations at the foot of Desk Tables have the names in
  the language.
- AC-9. What the language does not have shows in English.

## Not here

- The 29 functions that LibreOffice does not have, the values of the arguments
  and the notes stay in English in every language, and so do the texts that its
  translators left out (B-374).

## Assumptions

- D-283 has what no reference says.

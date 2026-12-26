<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The formats of cells

Part 6 of [phase C4](../phases/C4.md): what the Cell tab does with the value
of a cell, in the three apps. References: the surveys of the corpus read on
the Mac (NS-0355 to NS-0392, PS-1426 to PS-1440, PS-2604 to PS-2610, PS-3208
to PS-3220), the guide of Numbers for Mac ("Format dates, currency, and more",
"Create a custom cell format", "Add controls to cells"), the matrices of
iWork '09 (NCEL-12 to NCEL-20, TAB-28 to TAB-31), and the mockups
[tables/500 to 507, 510, 514 to 516 and 523](../mockups/README.md) (D-205).
Rows of the inventory: T084 to T089 and S125; of the backlog, B-015, B-122 and
B-137.

## Acceptance criteria

### The formats of the menu

- AC-1. Data Format lists Automatic, then Number, Currency, Percentage,
  Fraction, Numeral System, Scientific, Text, Date & Time and Duration, then
  the custom formats of the document, in the groups of mockup 510. Each format
  shows its own rows and no other. Text shows a sentence that says the content
  is kept as typed.
- AC-2. Decimals of Number, Percentage, Currency and Scientific goes from Auto
  up to 30. Auto shows as many as the number has. Going from one of these
  formats to another keeps the decimals.
- AC-3. Negative Numbers has the four looks of iWork: −100, 100 in red, (100),
  and (100) in red. The four write negatives as they show. Thousands Separator
  parts the thousands.
- AC-4. Currency lists the currencies by name with their signs, the one of the
  region first, and finds one by typing. Accounting Style puts the sign at the
  left edge and the negatives in parentheses.
- AC-5. Accuracy of Fraction has up to one, two or three digits, halves,
  quarters, eighths, sixteenths, tenths and hundredths, each with a sample.
- AC-6. Numeral System has Base from 2 to 36, Places from 0 to 32, and Negative
  Numbers as a minus sign or in two's complement. Two's complement is for bases
  2, 8 and 16 alone.
- AC-7. Date & Time has None and 21 forms of the date, and None and five forms
  of the time. Each item is a date written in that form, in the language and
  the order of the document.
- AC-8. Duration has Units, Automatic or Custom. Automatic shows the units that
  the duration has. Custom shows all those from Largest Unit to Smallest Unit,
  among weeks, days, hours, minutes, seconds and milliseconds. Style writes them
  as 0, as 0h or as 0 hours.
- AC-9. A change of one row changes that option alone in all the selected cells.
  Cells with different formats show Different Values, and a choice gives them
  all the one chosen. Each change is one step of Undo.
- AC-10. All of it works in a table of a page, of a sheet and of a slide.

### The formats in files

- AC-11. A file in ODF writes each format as a data style of ODF, so that
  LibreOffice shows the same text. What ODF has no place for stays in the
  extension of the table, and Desk opens what it saved with nothing lost.
- AC-12. The data styles of a file of LibreOffice become the formats of Desk:
  numbers, money, percentages, fractions, scientific, dates, times and
  durations. One with no equal becomes a custom format with its name.

### The custom formats

- AC-13. The sheet of mockups 514 to 516 makes a format of numbers, dates or
  text. The format is a field with pieces and free text between them. A piece
  enters by a click or a drag, moves by a drag, and goes away with Backspace.
  The arrow of a piece opens its menu.
- AC-14. The pieces and their menus are those of iWork (NS-0380 to NS-0391):
  the digits, the zeros and the separator of the integers; decimals or a
  fraction; the thirteen scales; the currencies; the four spaces; and the
  fourteen pieces of dates with their forms.
- AC-15. A format of numbers has up to three rules, each with a test, a value
  and a format of its own. The first that holds writes the number, and the last
  format writes it when none does (PS-2607).
- AC-16. The sample at the right follows each change. Done gives the format to
  the selected cells and keeps it in the menu. The Cell tab shows Sample and
  Edit Custom Format. Editing keeps the type and offers Delete Format, after
  which the cells go back to Automatic.

### Automatic

- AC-17. A new cell is Automatic. What is typed in it says how it shows: money,
  a percentage, a date, a duration such as "1h 30m", a fraction or scientific
  notation (NCEL-13). A typed value keeps the format chosen for its cell.
- AC-18. The result of a formula in an Automatic cell takes the format of what
  it adds, as money or a percentage.

### The controls

- AC-19. In a table of Desk Tables the menu has Checkbox, Star Rating, Slider,
  Stepper and Pop-Up Menu too (KS-0399). A cell shows its control, and a click
  changes the value in one step of Undo.
- AC-20. A checkbox is true or false. Space changes those selected by the first
  of them, 1 or Y turns them on, and 0 or N turns them off. A rating goes from
  0 to 5, also in halves, by a click on a star, by a digit, and by + and −. The
  decimal point adds a half, and a click on the only star takes it away.
- AC-21. A slider and a stepper have Minimum, Maximum, Increment and the format
  of their number. The slider has Position too, at the right or below. A number
  typed in the cell is brought into the range.
- AC-22. A pop-up menu has up to 250 items, which start as the values of the
  selected cells, or as three samples when they are empty. Items are added,
  renamed, moved and deleted in the tab. Start With is First Item or Blank.
  Space opens the menu of the cell.
- AC-23. A table with controls pasted in Desk Writer or Desk Slides keeps them
  as they show, and they answer there no more than any other cell (IOP-12). A
  file in ODF shows their value in LibreOffice, and the items of a pop-up menu
  as a menu there.
- AC-24. Search Commands of Desk Tables makes a Checklist and a Checklist With
  Sums, whose first column has checkboxes (T051). The Table button gets the
  kinds when the maker approves their picture.

## Decided on the record

D-221 to D-225 have what no reading, guide or standard says.

## Not here

- The rules of conditional highlighting are part 7 (T090).
- Stock quotes and the currencies that a network gives are out of scope (D-004).

# B-153: Settings and Help

Part 6 of [phase C1](../phases/C1.md). It comes after Desk Tables moved
into the shared window ([B-165-tables-in-the-shared-window.md](B-165-tables-in-the-shared-window.md)).
A screen is named here as its row of
[`screens.tsv`](../mockups/screens.tsv) names it: `writer/81-settings-general`
to `writer/83-settings-auto`, the same three of Desk Tables and Desk
Slides, and `slides/84-settings-slideshow`. The rows of
each page are those of `settings_dialog()` in
[`plan.py`](../interface/mockups/plan.py), which drew the pictures.

## Goal

The three apps show one Preferences dialog and one Help item, built in
`desk-ui`. What an app adds comes from
its profile. Today Desk Slides shows the settings of Desk Writer (B-153),
and the dialog is one page that scrolls (SF-06). The shortcuts window
comes with part 7 (AC-10).

## Acceptance criteria

The Preferences dialog:

- AC-1. One `AdwPreferencesDialog` with the pages General, Rulers and
  Auto-Correction, in the three apps. A profile can add pages: Desk
  Slides adds Slideshow, after General. No code asks which app is
  running: a row or a page that only one app has comes from its profile.
- AC-2. General has the groups of the mockup, in its order:
  - For New Documents (Spreadsheets, Presentations, by the profile):
    When Creating One (Show the Template Chooser or Use a Template), and
    Template, which opens the list of templates on a subpage and is off
    while the chooser is chosen.
  - Editing: Show Size and Position When Moving Objects, Curves Default
    to Bézier, then the rows of the profile. Desk Writer: Show Word
    Count. Desk Tables: Use Header Names as Labels and Show Suggestions
    When Editing Cells. Desk Slides: Scale Placed Images to Fit on
    Slide (D-144) and Show Slide Layouts When Adding a Slide.
  - Comments and Changes: Author and Text Size (Small, Medium, Large).
  - View: Default Zoom, and in Desk Writer the color of the invisibles.
- AC-3. Rulers has Units (Ruler Units, Show Units as Percentage, Place
  Origin at Center of Ruler, and Show Vertical Ruler but in Desk Tables)
  and Alignment Guides (Color, Show Guides at Object Center, Show Guides
  at Object Edges, Show Guides for Relative Sizing, Show Guides for
  Relative Spacing).
- AC-4. Auto-Correction has Spelling (Correct Spelling Automatically,
  Capitalize Words Automatically, Ignored Words), Formatting (Use Smart
  Quotes, Use Smart Dashes, Double Quotes, Single Quotes, Automatically
  Detect Lists, Make Links of Web Pages and Emails, Make Links of Phone Numbers, Apply Link
  Style, Superscript Numerical Suffixes) and Replacement (Symbol and Text
  Substitution, and Replacements on a subpage).
- AC-5. The Slideshow page of Desk Slides has Playing (Scale Slideshow
  to Fit the Display, Play Movies and Sounds Across Slides, Show the
  Pointer Only on a Link or a Movie, Pointer), Exiting (Require a
  Password to Exit, Exit After the Last Slide) and Presenter Display
  (Show On, Show the Presenter Notes). The page is built in C1 and its
  rows are kept; the slideshow that reads them comes with S4, as the row
  `slides-settings` of [`changes.tsv`](../mockups/changes.tsv) says.
  Until then the rows are off, as the items of the Play menu are.
- AC-6. Each row Desk has today keeps its setting and what it does,
  under the name of the mockup where the mockup has it: Show Word and
  Page Count is Show Word Count, Fix Capitalization is Capitalize Words
  Automatically, Use Spelling Suggestion is Correct Spelling
  Automatically, and Detect Email and Web Addresses is Make Links of Web
  Pages and Emails. A row of today that the mockup leaves out stays, in
  the group of its kind (D-082):
  - For New Documents: Default Font, in Desk Writer.
  - Editing: Move Objects Aside as Tables Grow, in Desk Writer and in Desk
    Tables, and Optimize Movies and Sounds.
  - View: Open New Documents in Screen View, in Desk Writer, Show
    Document Warnings, Links to the Web and Include Preview in Document.
  - Formatting: Single Quotes after Double Quotes, and Format Fractions
    Automatically after Superscript Numerical Suffixes.
- AC-7. A row of the mockup whose function Desk does not have yet shows
  off, and cites its backlog row in the code. Each such row has a phase:
  - Make Links of Phone Numbers and Apply Link Style: C3.
  - Use Header Names as Labels and Show Suggestions When Editing Cells:
    C4.
  - Show Slide Layouts When Adding a Slide: S1.
  - The rows of the Slideshow page: S4.
  - For New Spreadsheets and For New Presentations: part 10 of C1, which
    makes New go through the chooser in the three apps.
- AC-8. Ignored Words lists the words that Ignore and Learn Spelling
  kept, in order, on a subpage, each with a button that forgets it, and
  a row that adds a word, as the sheet of Pages has + and −. Its
  subtitle counts the words. Text Size offers the nine sizes of Pages,
  12 to 28 points, where the mockup draws Small, Medium and Large, and
  sets the size of the text of the comments in the sidebar and on the
  page (D-083). Default Zoom gains Automatic, first, which fits the
  width of the window (the three rows of B-128 in the settings).
- AC-9. The dialog keeps the title Preferences, and the main menu item
  Preferences, as GNOME apps name them (D-022). The mockups call the
  screen Settings.

The Keyboard Shortcuts dialog:

- AC-10. The shortcuts window is built with part 7, which writes each
  command once with its key (B-168): the mockup `*/85-shortcuts` draws
  it fed by that register, with the sections Windows, Panes, Text and
  Objects and those of the profile. Built now, its lists would be
  written by hand a third time. Part 6 leaves it as it is.

Help:

- AC-11. The main menu has Preferences, Keyboard Shortcuts, Help and
  About, in that order, in the three apps. Help shows where the profile
  names a guide, and F1 opens it; Desk Tables and Desk Slides get their
  guides with B-138 (T3) and B-154 (S5).

## How it is checked

- `tests/ui/settings.py` opens Preferences in each app and reads the
  pages, the groups and the rows by the accessibility tree, against the
  lists of AC-2 to AC-5, and checks that the rows of AC-7 are off.
- `crates/desk-ui` tests: a row of the profile reaches its page; the
  ignored words are listed and forgotten; Automatic keeps its key.
- `ci/compare-mockup.py` for each screen of the settings: a difference left becomes a row of the backlog with its
  phase.
- On the Mac, the comparison with the Settings of Pages, Numbers and
  Keynote 16.0, when the session can reach it.

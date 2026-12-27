# The window for the current iWork target (2026-11-16)

The target of Desk is feature parity with the current iWork (Pages, Numbers
and Keynote 15.4). Two windows were proposed for it, N and M, and a variant
of the second, M+. **M+ was chosen on 2026-11-16 (decision D-008).** N and M
stay here as the record of what was compared.

The pictures are drawn with the real GTK 4.24 and Libadwaita 1.10, at
1280 × 720, by the generator in [`../mockups`](../mockups)
(`proposals.py`). None of them is implemented yet: the three apps keep
interface B until phase B1 of the [roadmap](../../roadmap.md), and
[docs/interface/README.md](../README.md) describes M+ and the
steps that take the apps there.

| | N: current iWork | M: mix with the HIG |
| --- | --- | --- |
| Idea | The window of Pages, Numbers and Keynote 15.4, with Libadwaita widgets where they exist | The same model as the 15 (contextual Format pane, tabs, no format bar), put where the HIG puts each thing |
| Top bar | Toolbar with 12 or 13 items of icon and caption: View, Zoom, Add, the objects, and Format, Animate and Document | Header bar with icon buttons, the window title and the main menu; one Insert button |
| Navigation | Pane under the toolbar | Sidebar of the height of the window, with the content switcher |
| Right pane | The Format, Animate, Arrange and Document buttons of the toolbar choose what it shows | One Inspector button; Format, Animation, Data and Document are chosen inside the pane |
| Several documents | Tabs (`AdwTabBar`) | Tabs (`AdwTabBar`) and the Open Documents button |
| Sheets of Tables | Tabs under the toolbar, with Add at the start, as in Numbers | Switcher in the bottom bar, beside the instant calculations |
| Formula of Tables | In the bottom bar, like the smart cell view of Numbers | Formula bar under the header |
| Zoom | Toolbar item | Control overlaid on the document |
| Word count | Overlaid on the document | Overlaid on the document |
| Find | In the View menu and with Ctrl+F | Button in the header bar |

## M+: M with the objects in the header (chosen)

M+ was drawn so that no function that N shows stays hidden in M: Table,
Chart, Text, Shape, Media and Comment return to the header as icon buttons
with a tooltip, beside Insert, which keeps the rest (breaks, fields, notes).
The HIG accepts it: they are the most used actions of the window.

![Desk Writer M+](writer-m-plus.png)
![Desk Tables M+](tables-m-plus.png)
![Desk Slides M+](slides-m-plus.png)

Where each thing that N shows in its toolbar is found:

| In N, explicit in the toolbar | In M and in M+ |
| --- | --- |
| Table, Chart, Text, Shape, Media, Comment | M: inside the Insert button. M+: icon buttons in the header |
| View | The sidebar button and the content switcher at the top of the sidebar |
| Zoom | Control overlaid on the document |
| Add page or slide | The + button at the top of the sidebar |
| Format, Document, Animate, Arrange | The Inspector button, and the choice at the top of the pane |
| Category and Pivot table | The Data tab of the Inspector, and Insert |
| Play | Button in the header |
| Sheets as tabs at the top | Switcher in the bottom bar |

## N: current iWork

![Desk Writer N](writer-n.png)
![Desk Tables N](tables-n.png)
![Desk Slides N](slides-n.png)

## M: mix with the HIG

![Desk Writer M](writer-m.png)
![Desk Tables M](tables-m.png)
![Desk Slides M](slides-m.png)

## Desk's own components

Components that Libadwaita 1.10 does not have and that Desk builds following
the HIG. They are the ones to review at each new release of Libadwaita. In
the generator, their id starts with `proprio.`.

| Component | N | M and M+ | What to review |
| --- | --- | --- | --- |
| Toolbar item with an icon and a caption under it | Yes, 12 or 13 per window | No | Whether Libadwaita gains a button with a caption under it, or a toolbar of its own |
| Page, sheet grid and slide (the document area) | Yes | Yes | They belong to Desk in any case |
| Page and slide thumbnails | Yes | Yes | The same |
| Table, object and chart style swatches in the Inspector | Yes | Yes | Whether a swatch gallery appears |
| Instant calculation chips | Yes | Yes | Whether a chip widget appears |
| Colors popover: the palette of the HIG, the colors of the document, the eyedropper, Custom… and None (`crate::color_popover`) | No | Yes | Whether Libadwaita gains a color popover or palette; GTK's own `GtkColorChooser` is deprecated |
| Shape library popover: a search entry, a row of flat toggle buttons that scrolls to the sides, and a `GtkListView` with a title and rows of six shapes for each category, with a context menu on each shape (`crate::shape_popover`, W113) | No | Yes | Whether Libadwaita gains a searchable grid picker, such as an emoji or symbol chooser to reuse |
| Saved Fills popover: a grid of fill swatches with Save Fill and a right-click Delete (`crate::fill_rows`, W121) | No | Yes | Whether Libadwaita gains a swatch grid or color palette widget |
| Drawing bar: linked toggle buttons for the pen, pencil, crayon, fill and eraser, a colour button, a width and Done, under the header bar while a drawing is drawn (`crate::drawing_bar`, W117) | No | Yes | Whether Libadwaita gains a tool palette or a toolbar of tools for drawing |
| Rows of the Inspector: `AdwSpinRow` with the unit under its title, a field that shows … while the selected objects differ, and rows with a switch, a list or a slider that take more controls at their end, where `AdwSwitchRow` and `AdwComboRow` take none (`crate::rows`) | No | Yes | Whether Libadwaita gains a slider row, a shared value in `AdwSpinRow`, and controls after the switch or the list of a row |
| Trim bar: the length of a movie or a sound, with the part that plays between two handles, dragged with the pointer in the row Trim; the fields Start and Stop under it set the same times with the keyboard (`crate::trim_bar`, W118) | No | Yes | Whether Libadwaita gains a range slider with two handles, as a trim control of media |
| Levels bar: the histogram of the red, the green and the blue of an image over three markers, moved with the pointer or with the arrow keys, in the window Adjust Image (`crate::levels_bar`, W110) | No | Yes | Whether Libadwaita gains a slider with several markers |
| Waveform: how loud a recording is along its length, with a red line where it plays and two handles that choose a part, moved with the pointer or with the arrow keys, in the windows Record Audio and Edit Recording (`crate::waveform`, W118) | No | Yes | Whether Libadwaita gains a waveform or a range slider with two handles |
| Media button: a round button drawn on the page, in the middle of a selected movie, or the sound itself, with the ring of a selected one; the button Play of the Inspector does the same with the keyboard and for screen readers (`crate::view::MediaButton`, W118) | No | Yes | Whether GTK gains a video widget that takes a control of the app, and can be turned |
| Comment on the sheet or the slide itself: a box in the color of its author, over the objects, always open, with the name, the date and the text to write in; it moves by its heading and is resized by its corner, with the pointer or the arrow keys, and Delete shows under the pointer or with the focus (`crate::surface_comments`, T174, S158) | No | Yes | Whether Libadwaita gains a note or a box over the content |
| Styles popover: a heading with a + button over a boxed list of `AdwActionRow`, each with how the style looks, a check on the one in use, and an arrow that opens its menu (`crate::styles_popover`, SF-36, SF-39). The paragraph styles select the row in use instead, which has Update when the text changed over it (mockup writer/67) | No | Yes | Whether Libadwaita gains a list row that opens a menu, or a popover of its own for long lists |
| Types of chart: tiles with a picture and a name in a `GtkFlowBox`, four a line. The Chart button has `AdwToggleGroup` for 2D, 3D and Interactive over an `AdwCarousel` of color schemes, and the row Chart Type lists all of them under headings (`crate::chart_types`, T116, mockups 63 and 560) | No | Yes | Whether Libadwaita gains a grid of choices with pictures |
| Chart Colors popover: pages of sets, each a strip of fills in a `GtkFlowBox`, with `AdwCarousel` and its dots, and a preview in the chart under the pointer (`crate::chart_pane`, T126) | No | Yes | Whether Libadwaita gains a swatch grid or color palette widget |
| Bars of a table: the letters of the columns and the numbers of the rows around a table whose cells are selected, with a round button at each corner and three dots on the cells, drawn on the page; what they do is also in a menu, in the Inspector or in the command search for the keyboard and for screen readers, but for moving rows and columns (`crate::reference_tabs`, B-122) | No | Yes | They belong to Desk in any case |
| Data of a chart: a panel under the document with a heading, `AdwToggleGroup` for Rows as Series and Columns as Series, a close button and the table of the data with the bars of a table, where each series has a sample of its color (`crate::chart_data`, GRF-03, mockups writer/566 and slides/566) | No | Yes | It belongs to Desk in any case |
| Bar of the cells of a chart: a toolbar over the tabs of the sheets, in a `GtkRevealer`, with a `GtkMenuButton` for what the series are, a hint and Done, while the letters and the numbers of a table show which lines are series (`bars.rs` of `desk-tables` and `crate::reference_tabs`, NGRF-04, mockup tables/564) | No | Yes | It belongs to Desk in any case |
| Field of a format: a line of text with the pieces of a custom format in it, as buttons with a menu of their forms, and free text between them; a piece enters by a click or a drag and goes away with Backspace (`crate::pattern_field`, T086, mockups tables/514 to 516 and 523) | No | Yes | When Libadwaita has an entry with buttons in its text |
| Formula editor: a bar over the cell with a handle to drag it, a menu, the formula with its functions and references as colored buttons, Cancel and Accept (`crate::formula_field` and `crate::editing::formula`, T103, D-233, mockup tables/520) | No | Yes | When Libadwaita has an entry with buttons in its text, or a bar that floats over a canvas |
| Control of a cell: a dark bar beside the selected cell of a spreadsheet, with the slider, the − and + of the stepper or the button that opens the pop-up menu of the cell (`crate::editing::cell_controls`, T088, D-225) | No | Yes | When Libadwaita has controls over a canvas |
| Buttons of lines: toggle buttons with a small square, whose thick sides are the borders or the gridlines that they choose, in a grid of nine for the cells and in a row for a paragraph (`crate::line_button`) | Yes | Yes | Whether a chooser of borders appears |

The rest is native: `AdwHeaderBar`, `AdwTabView` and `AdwTabBar`,
`AdwOverlaySplitView`, `AdwToolbarView`, `AdwSidebar`, `AdwToggleGroup`,
`AdwInlineViewSwitcher`, `AdwPreferencesGroup` and the `Adw*Row` rows,
`GtkPopover`, and the overlaid controls with the `osd` and `toolbar` classes.

## Conflicts with the HIG

| Point of the HIG | N | M and M+ |
| --- | --- | --- |
| Header bar with few controls, as icons | Conflicts: 12 or 13 items with a caption | Follows; M+ adds six icon buttons |
| Window title in the header bar | Conflicts: the title appears only on the tab | Follows |
| Main menu at the end of the header bar | Follows (iWork has none; it was added) | Follows |
| Sidebar of the height of the window | Conflicts in part: the pane is under the toolbar | Follows |
| One level of tabs per window | Conflicts in Tables: document tabs and sheet tabs, one above the other | Follows: the sheets are in a switcher at the bottom |
| Find from a button in the header bar | Conflicts: only from the menu and the shortcut | Follows |
| Narrow windows (breakpoints) | The toolbar needs about 1150 px; below that the items go to a menu | Like interface B: collapses the sidebar and then the Inspector |

## What all of them change from interface B

- The format bar goes away: what it held moves to the Format pane.
- The bottom bar of Writer and Slides goes away; the word count is overlaid.
- Documents open in tabs, no longer one window each.
- The sheets of Tables leave the sidebar.
- The "Edited" subtitle goes away: saving is automatic.

## Drawing them again

```sh
cd docs/interface/mockups
./run.sh out writer-m tables-m slides-m writer-n tables-n slides-n
```

The scenes are written in English. `DESK_MOCKUP_LANG=pt` draws them in
Brazilian Portuguese with `pt_BR.tsv`, for the Portuguese page of the site;
a string the table does not know shows in English in the picture.

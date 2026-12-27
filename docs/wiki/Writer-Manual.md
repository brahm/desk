Word processing and page layout in one app

For Desk Writer 0.8, the beta

## Contents

- [Welcome to Desk Writer](#welcome-to-desk-writer)
- [Tools and techniques](#tools-and-techniques)
- [Creating, opening and saving](#creating-opening-and-saving)
- [Pages and document parts](#pages-and-document-parts)
- [Reviewing and revising](#reviewing-and-revising)
- [Working with text](#working-with-text)
- [Working with styles](#working-with-styles)
- [Paragraphs, lists and columns](#paragraphs-lists-and-columns)
- [Images, shapes and other objects](#images-shapes-and-other-objects)
- [Tables](#tables)
- [Charts](#charts)
- [Mail merge](#mail-merge)
- [Printing and exporting](#printing-and-exporting)
- [Templates of your own](#templates-of-your-own)
- [Languages and accessibility](#languages-and-accessibility)
- [Keyboard shortcuts](#keyboard-shortcuts)

## Welcome to Desk Writer

What Desk Writer is, and how this manual is laid out.

Desk Writer is the word processor of Desk, the office suite for GNOME. Whatever you write, from a school paper or a letter to the flyer of a bakery or a book, you start from a template or a blank page, type, and give the text and the pages the look you want with styles and the Inspector. Pictures, shapes, tables and charts sit in the text or float on the page, and the text flows around them.

Desk Writer makes two kinds of document:

- **Word processing documents**, for text that flows from page to page: letters, reports, papers, books. Pages are added as you type.
- **Page layout documents**, for designs where you place every block yourself: flyers, posters, newsletters, cards. Text lives in text boxes that you can link so that it runs from one to the next.

Desk Writer saves in OpenDocument (`.odt`), the standard format that LibreOffice and other programs read too. It opens Word documents (`.docx`), Pages documents, from Pages '09 to the current one, and exports PDF, Word and EPUB. It works without an account or an internet connection, and nothing in it needs a subscription.

This manual follows the order of the user guide of Pages '09, which many people learned from: the first chapter tours the window, the next ones go through the work of a document, from the first page to printing and exporting, and each chapter takes its features one by one. The clips were recorded from Desk Writer itself, running on GNOME. Click a picture to play its clip.

> Desk Writer has a shorter guide built in: press <kbd>F1</kbd> or choose *Main Menu › Help*. To see every keyboard shortcut, press <kbd>Ctrl</kbd>+<kbd>?</kbd>.

## Tools and techniques

The window and the tools you use in every document.

### The window

Every document opens in a tab of a window. The window has four parts:

- **The header bar**, at the top. On the left are the *Sidebar* button, the *Insert* menu and the buttons that add objects: *Table*, *Chart*, *Text Box*, *Shape*, *Media* and *Comment*. In the middle are the name of the document and its folder. On the right are *Open Documents*, *Find*, the *Inspector* button and the *Main Menu*.
- **The sidebar**, on the left, which shows the page thumbnails, the table of contents, the styles, the comments or the search results.
- **The Inspector**, on the right, which holds all the formatting. Its *Format* page changes with what is selected (text, a picture, a shape, a table, a chart) and its *Document* page holds the settings of the whole document.
- **The page**, with the word count and the zoom over its bottom edge.

Desk is made for screens of 1280 × 720 pixels or larger. On a smaller screen the window still opens, with a notice that parts of it might not fit.

### The Inspector

Where the Pages '09 had a format bar, a Fonts window, a Colors window and an Inspector window, Desk Writer keeps everything in one Inspector beside the page, as the current Pages does. Press *Inspector* in the header bar, or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>I</kbd>, to show or hide it.

- With text selected, *Format* has the *Style* tab (paragraph style, font, alignment, spacing, lists), the *Layout* tab (indents, tabs, borders, columns) and the *More* tab (pagination, links, hyphenation and the style of the next paragraph).
- With an object selected, it has the tabs of that object: *Image*, *Text* and *Arrange* for a picture; *Table*, *Cell*, *Text* and *Arrange* for a table; *Chart*, *Axis*, *Series* and *Arrange* for a chart.
- *Document* has the *Document*, *Section*, *Bookmarks* and *Info* tabs.

### Seeing your document

The zoom is at the bottom right of the page: *Zoom Out*, the percentage, which opens a menu of sizes, and *Zoom In*. The *View* menu, in the Main Menu, has the rest:

- **One or two pages** side by side.
- **Page Thumbnails** and the **Table of Contents** in the sidebar (<kbd>F9</kbd> shows the sidebar). Drag a thumbnail to move its section; click a heading of the table of contents to go to it. The table of contents follows the headings as you type them.
- **Screen View** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>), which lays the text out in one flow as wide as the window, for reading and writing without the pages; *Text Size* makes it larger or smaller, and a notice says what it hides.
- **Outline**, which shows the document as its headings, to move whole parts of it up and down.
- **Invisibles** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd>), the marks of spaces, tabs, breaks and paragraphs; **Layout** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>), the lines of the margins, columns and boxes; and the **Ruler** (<kbd>Ctrl</kbd>+<kbd>R</kbd>).
- **Full screen** with <kbd>F11</kbd>.

[<img src="clips/en/writer/views.webp" width="640" alt="The page thumbnails in the sidebar, the zoom, and Screen View." />](clips/en/writer/views.mp4)  
*The page thumbnails in the sidebar, the zoom, and Screen View.*

To go somewhere in a long document, use *Go to Page* in the View menu, or *Navigate By*, which steps by page, section, heading, comment, change, bookmark or search match.

### Searching the commands

Every command of Desk Writer can be found by its name. Press <kbd>Ctrl</kbd>+<kbd>/</kbd>, type a few letters of what you want to do, and press <kbd>Enter</kbd> to run the command you pick. It is the quickest way to reach a command whose place you do not remember.

[<img src="clips/en/writer/command-search.webp" width="640" alt="A heading made upper case from the command search." />](clips/en/writer/command-search.mp4)  
*A heading made upper case from the command search.*

### Warnings and preferences

When a document opens with something Desk Writer could not keep, such as a font you do not have, a banner says so. *See Warnings* lists each problem, and lets you choose a font to use in place of a missing one.

*Main Menu › Preferences* (<kbd>Ctrl</kbd>+<kbd>,</kbd>) has the settings shared by your documents: the template for new documents, your author name, the units of the rulers, the default font, and the corrections made as you type (smart quotes and dashes, fractions, the replacement list).

Desk Writer follows the light or dark style of GNOME. Your documents stay on white paper in both.

## Creating, opening and saving

Templates, the files Desk Writer opens, and how it keeps your work.

### Creating a document

When Desk Writer opens with no document, it shows the template chooser. *Basic* has *Blank*, for a word processing document, and *Blank Layout*, for a page layout one; *Stationery* has envelopes of the size used in your region; *My Templates* has the templates you saved.

#### To start a new document

1.  Press <kbd>Ctrl</kbd>+<kbd>N</kbd>, or choose *Main Menu › New Document*.
2.  Double-click a template. The document opens in a new tab, ready for typing.

[<img src="clips/en/writer/new-document.webp" width="640" alt="The template chooser, Blank, and the first words." />](clips/en/writer/new-document.mp4)  
*The template chooser, Blank, and the first words.*

> To skip the chooser, pick a template under *For New Documents* in Preferences. <kbd>Ctrl</kbd>+<kbd>N</kbd> then starts straight from it.

### Opening a document

Press <kbd>Ctrl</kbd>+<kbd>O</kbd>, or choose *Main Menu › Open Recent* for a document you used lately. You can also open a document from Files, or drop it on the window. Desk Writer opens:

- OpenDocument text (`.odt`), from Desk, LibreOffice and others, and OpenDocument templates (`.ott`);
- Word documents (`.docx`);
- Pages documents, both those of Pages '09 and those of the current Pages.

A Pages or Word document opens as a new, untitled document, so that its file stays as it was. Anything that could not be kept is listed in the warnings.

### Several documents

Each document has a tab. <kbd>Ctrl</kbd>+<kbd>Page Up</kbd> and <kbd>Ctrl</kbd>+<kbd>Page Down</kbd> go to the previous and the next one, <kbd>Alt</kbd>+<kbd>1</kbd> to <kbd>Alt</kbd>+<kbd>9</kbd> to the first nine, and *Open Documents* in the header bar shows them all side by side. Drag a tab out of the window to give it a window of its own.

### Saving, and the versions of a document

Press <kbd>Ctrl</kbd>+<kbd>S</kbd> to save. The first time, Desk Writer asks for a name and a folder. From then on it saves on its own as you work, so closing a document never asks whether to save it.

Desk Writer keeps versions: the document as it was when you opened it, and as it was each time you pressed <kbd>Ctrl</kbd>+<kbd>S</kbd>.

#### To go back to an earlier version

1.  Choose *Main Menu › Browse Versions*.
2.  Pick a version. *Restore* makes it the document again; opening it as a copy lets you take parts of it.

To rename a document, click its name in the header bar. *Save As* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>) saves it somewhere else, and *Duplicate* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd>) opens a copy. A new document that you have not saved yet keeps a recovery draft, so it is not lost if the app closes.

### Protecting a document

- *Main Menu › Set Password* asks for the password each time the document opens, with a hint to help you remember it. Without the password, the document cannot be opened, by Desk Writer or by LibreOffice. *Change Password* changes or removes it.
- *Main Menu › Lock Document* keeps the document from changes until you unlock it from the banner at the top of the window.

### Document information

The *Info* tab of the Document page of the Inspector (<kbd>Alt</kbd>+<kbd>Enter</kbd>) has the title, author, keywords and comments of the document, and counts its words, characters, paragraphs and pages. The word count is also always at the bottom of the page: click it to choose what it counts, or select some text to count only the selection.

## Pages and document parts

Paper and margins, sections, headers and footers, notes, and the table of contents.

### Paper, orientation and margins

The *Document* tab of the Document page of the Inspector sets the paper, landscape or portrait, the four margins, and *Facing Pages*, which gives left and right pages mirrored margins and headers, as in a book. It also turns headers and footers on and off, sets hyphenation and ligatures for the whole document, and turns a word processing document into a page layout one (*Document Body*).

[<img src="clips/en/writer/document.webp" width="640" alt="The Document tab: the page turned to landscape and back, then facing pages." />](clips/en/writer/document.mp4)  
*The Document tab: the page turned to landscape and back, then facing pages.*

### Breaks

*Insert › Break* has a page break (also <kbd>Ctrl</kbd>+<kbd>Enter</kbd>), a column break, a line break (also <kbd>Shift</kbd>+<kbd>Enter</kbd>), a section break and a layout break. To keep a paragraph from being split, or to keep it with the next one, use the pagination options of the *More* tab; they also control widows and orphans, the lone lines at the top or bottom of a page.

### Sections

A section is a part of the document with its own page settings: its columns, headers and footers, page numbers and page background. A chapter is often a section.

#### To start a new section

1.  Put the cursor where the section should begin.
2.  Choose *Insert › Break › Section Break*.
3.  In the *Section* tab of the Document page, set its columns, whether it starts on a right page, its page numbers (continued, or starting again), and whether its first page hides the header and footer.

In the page thumbnails, a section's pages are grouped: drag them to move the whole section, or use the menu of a thumbnail to duplicate or delete it.

### Headers, footers and page numbers

Turn on *Headers* or *Footers* in the Document tab, then click in the header or footer on the page to type in it. A header has three fields, on the left, in the middle and on the right. *Insert › Field › Page Number*, *Page Count* and *Date and Time* put fields that update by themselves. *Insert › Auto Page Numbers* places the numbers for you.

### Footnotes and endnotes

*Insert › Footnote* puts a mark at the cursor and a note at the bottom of the page. In the Document tab, under *Notes*, choose footnotes, endnotes at the end of the document or at the end of each section, the format of their marks (numbers, Roman numerals, letters or symbols), whether they restart on each page or section, and the space between them. Click a mark to go to its note, and the number of a note to go back.

### Page templates and master objects

In a page layout document, a page template is a page you reuse: its text and media placeholders, its background and its objects. *Add Page* in the header bar adds a page from a template, and the *Section* tab changes the template of a page or reapplies it. *Edit Page Templates* opens the templates for changes.

In any document, an object moved to the section layout, such as a logo or a watermark, shows on every page of the section behind the text. The *Section* tab also sets the page background: a colour, a gradient or a picture.

### Table of contents

*Insert › Table of Contents* lists the headings of the document, of its section, or up to the next table of contents. In the Document page, *Styles to Include* chooses which paragraph styles it lists, and *Make Page Numbers Links* turns its entries into links. It updates as you write; *Update Now* updates it at once.

### Bookmarks and links

A bookmark names a place in the document. Add one with *Insert › Bookmark*; the *Bookmarks* tab lists them. *Insert › Link* turns the selected text or object into a link to a web page, an email address, a phone number, another document, a bookmark or, in a page layout document, a page. An object with a link shows a round arrow in its lower right corner. Click it to see or change the link, or to follow it.

## Reviewing and revising

Comments, highlights and tracked changes, to work on a document with others.

### Comments

#### To add a comment

1.  Select some text, an object or a table cell.
2.  Press *Comment* in the header bar, or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd>.
3.  Type the comment.

[<img src="clips/en/writer/comments.webp" width="640" alt="A comment on a selected word." />](clips/en/writer/comments.mp4)  
*A comment on a selected word.*

Comments show in the margin and on the *Comments* page of the sidebar, where they can be answered, so that a comment becomes a conversation. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>K</kbd> goes to the next comment. A highlight (*Insert › Highlight*, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd>) marks text without a comment; type in it to make it one.

### Tracking changes

With change tracking on, what you type and delete is kept as a change, in the colour of its author, until someone accepts or rejects it. It works in the body text, in notes, headers, footers, text boxes and shapes.

#### To track changes

1.  Open the bar of comments and changes from the View menu, and turn on *Record Changes*.
2.  Edit the document. Insertions are underlined and deletions struck through, with a bar in the margin.
3.  To decide on the changes, select one and use the *Tracking Actions* menu to accept or reject it, or all of them. *Previous* and *Next* go through the comments and changes in the order of the pages.

[<img src="clips/en/writer/track-changes.webp" width="640" alt="An insertion and a deletion recorded as changes." />](clips/en/writer/track-changes.mp4)  
*An insertion and a deletion recorded as changes.*

### Your name and colour

Your comments and changes carry the name set under *Author* in *Preferences › General*. *View › Author Color* picks the colour they show in, one per document, so that the changes of each person stand apart.

## Working with text

Fonts and their look, typing aids, finding and replacing, and spelling.

### Selecting text

Drag over text, or double-click a word and triple-click a paragraph. Hold <kbd>Shift</kbd> with the arrow keys to select from the keyboard, and <kbd>Ctrl</kbd> while you drag to add another piece of text to the selection, so that you can format words in different places at once.

### Fonts, size and style

Select the text, then use the *Font* group of the *Style* tab: *Family* opens the font chooser, with your collections and a preview; *Type* picks the weight and width; *Size* sets the size in points; and the four buttons make the text **bold** (<kbd>Ctrl</kbd>+<kbd>B</kbd>), *italic* (<kbd>Ctrl</kbd>+<kbd>I</kbd>), underlined (<kbd>Ctrl</kbd>+<kbd>U</kbd>) or struck through.

[<img src="clips/en/writer/format-text.webp" width="640" alt="Words made bold and italic, and a heading centred, from the Inspector." />](clips/en/writer/format-text.mp4)  
*Words made bold and italic, and a heading centred, from the Inspector.*

### Colour and fills

*Fill* gives text a colour, a gradient that runs across the whole selection, an advanced gradient of several colours, or a picture. *Saved Fills* keeps the fills you use often. Under *Advanced Options* are a character background colour, the baseline, character spacing, ligatures and capitalization. *Outline*, further down, draws a line around the letters, with its style, its colour and its width; an outlined text also has *No Fill*, which leaves the line alone.

Capitalization has *All Caps*, *Small Caps*, *Title Case* (which leaves short joining words in lower case) and *Start Case*. Unlike typing the text again, it can be turned off and leaves the letters as you typed them.

### Drop caps

Turn on *Drop Cap* in the Style tab to set the first letters of a paragraph as tall as several lines. *Drop Cap Styles* has ready-made looks, and you can set the number of lines and letters, raise it above the first line, give it a background shape and a border, and let the text follow its shape.

### Typing aids

- Smart quotes. Straight quotes become curly quotes as you type. In Preferences, *Double Quotes* and *Single Quotes* have eight styles each.
- Smart dashes. Two hyphens become a dash. The switch is apart from the one of the quotes.
- Links. A web or email address becomes a link when you type a space after it. Turn on *Make Links of Phone Numbers* for phone numbers. With *Apply Link Style* on, the text of a new link takes the character style Link, blue and underlined.
- Automatic fractions. With *Format Fractions Automatically* on, 1/2 becomes ½.
- Text replacement. A list in Preferences replaces what you type, such as (c) with ©.
- Special characters. <kbd>Ctrl</kbd>+<kbd>.</kbd> opens the emoji and symbol chooser of GNOME.
- Fields. *Insert › Field* adds the date and time, the page number and count, the file name, and merge fields.
- Equations. *Insert › Equation* (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd>) takes LaTeX or MathML with a live preview; the equation sits in the line at the size and colour of the text. Select it to change its size and its colour in the *Style* tab, and use *Edit Equation* there or in its context menu to write it again.

### Finding and replacing

Press <kbd>Ctrl</kbd>+<kbd>F</kbd> to find text: the matches light up as you type, and <kbd>Ctrl</kbd>+<kbd>G</kbd> goes to the next one. <kbd>Ctrl</kbd>+<kbd>H</kbd> shows the replace field. The menu of the gear has *Match Case* and *Whole Words*, and puts a tab or a line break in the field. The magnifier opens your last searches. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F</kbd> lists every match in the sidebar.

[<img src="clips/en/writer/find-replace.webp" width="640" alt="Every match of a word replaced at once." />](clips/en/writer/find-replace.mp4)  
*Every match of a word replaced at once.*

### Spelling and grammar

Misspelled words are underlined as you type, in the language of the text. Right-click one to choose a correction, learn the word or ignore it, or press <kbd>Ctrl</kbd>+<kbd>;</kbd> to go to the next one. *Spelling and Grammar* (<kbd>Ctrl</kbd>+<kbd>:</kbd>) is a page of the sidebar. It shows each mistake with guesses for it, and *Guess* finds more for the word in the field. *Language* chooses the dictionary for every text, and *Check Grammar* marks the grammar too. The menu of a word also looks it up in the dictionary.

Right-click a word that Desk corrected to put back what you typed, or to never correct it again.

### Hyphenation

Hyphenation is set for the whole document in the Document tab, and turned off for single paragraphs in the More tab. A word you never want broken can be marked from its menu.

## Working with styles

One change to a style changes every paragraph that has it.

A style is a named set of formatting. Paragraph styles give their look to whole paragraphs (a heading, the body text, a caption), character styles to words inside a paragraph (an emphasis, a name), and list styles to the labels and indents of lists. Using styles keeps a document consistent, builds its table of contents, and lets you change its whole look at once.

### Applying a style

Open *Paragraph Style* at the top of the Format pane, or *Character Style* in the group Font, and choose a style: each name shows in the look of its style. You can also show the styles in the sidebar with <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> and click one. The keys <kbd>Ctrl</kbd>+<kbd>1</kbd> to <kbd>Ctrl</kbd>+<kbd>8</kbd> apply the styles you assign to them.

[<img src="clips/en/writer/styles.webp" width="640" alt="A new heading and its text, styled from the sidebar." />](clips/en/writer/styles.mp4)  
*A new heading and its text, styled from the sidebar.*

### The size, the spacing and the height of letters

*Font*, *Character Spacing*, *Baseline* and *Transformations*, in the context menu of selected text, change its letters a step at a time. *Bigger* and *Smaller* go by one point from the size that each part has. *Tighten* and *Loosen* bring the letters closer or further apart. *Superscript* and *Subscript* make them small and high or low, and the same command takes that back; *Raise* and *Lower* move them by a point. *Transformations* changes the text itself: its case, or the full and half width forms of Chinese, Japanese and Korean text.

### Changing a style

When you change the look of a paragraph that has a style, its name shows with an asterisk. *Update*, beside the name, applies the change to the style, so that all its paragraphs follow. The arrow of a style in the list opens its commands: *Clear Override* takes the change back, and the others rename the style, delete it or give it a shortcut. The *+* over the list creates a style from the selection. The styles in the sidebar have the same commands in their menu. The buttons at the bottom of the sidebar show or hide the character and the list styles. The menu of the *+* there has *Show Only Styles in Use*. It leaves only the styles that some text of the document has.

### Copying a look

*Copy Style* and *Paste Style* give the look of one thing to another. Select some text and press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>C</kbd>, then select the other text and press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd>. With only some letters selected, the letters change and the paragraph stays as it is; with whole paragraphs, the paragraph style goes too. The same two commands, which the context menu has as well, act on a shape, a picture, a line, a chart and the cells of a table, and you can paste on several at once. *Import Styles*, in the menu of the styles, brings the styles of another document into this one.

### Object, table and chart styles

Shapes, text boxes, pictures, movies, tables and charts have styles too, shown at the top of their tabs in the Inspector. Click one to apply it, and *New Style from Selection*, the button after the last, makes one from the selected object. The style of a shape or a text box also sets its text: press Alt and click, or choose *Apply Shape Style Only* in the menu of the style, to leave the text as it is. Drag a sample to change its place, or press Alt and an arrow key with the focus on it. *Create Style from Image* in the same menu makes a style with the colors of an image, and so does an image dropped on a sample. For text boxes, *Set as Default Text Box Appearance* gives the new text boxes of the document the look of the selected one.

## Paragraphs, lists and columns

Alignment, spacing, tabs and borders, lists of every kind, and columns.

### Alignment, spacing and indents

The *Alignment* group of the Style tab aligns paragraphs to the left, centre or right, or justifies them; the button beside them sets the direction of the paragraph, right to left or left to right. The buttons of *Indent* move the paragraph, or the item of a list, one step in or out. *Spacing* sets the line spacing, in lines or in points with *At Least*, *Exactly* and *Between*, and the space before and after. The *Layout* tab has the indents, the tab stops with their alignment, their leader and the decimal character, and the columns. Under *Background and Borders*, *Border* chooses the line, and the buttons of *Sides* put it above, below, on the left, on the right or around; *Rounded Corners* works with a border around. You can also drag the indents and tabs on the ruler.

### Lists

Start a line with a number and a full stop, a letter, or a hyphen, then type a space: Desk Writer turns it into a list. <kbd>Tab</kbd> and <kbd>Shift</kbd>+<kbd>Tab</kbd> at the start of an item move it a level in or out, and pressing <kbd>Enter</kbd> on an empty item ends the list.

[<img src="clips/en/writer/lists.webp" width="640" alt="A numbered list typed as text, with a second level." />](clips/en/writer/lists.mp4)  
*A numbered list typed as text, with a second level.*

*Bullets & Numbering* in the Style tab has the look of a list. *List Style* opens the ready styles, such as *Bullet*, *Lettered* and *Harvard*. Click one to use it, or press *+* to make one from the selection. The arrow of each style opens its commands. *Redefine from Selection* gives the style the look of your list. *Clear Override* takes your changes away. An asterisk after the name says that the list has changes of its own.

*Kind* chooses text bullets, image bullets or numbers. *No Bullets* takes the labels away and leaves the text where it is. *Ready Bullets* and *Ready Images* have bullets to choose from. *Number Format* has letters, Roman numbers and the numbers of Chinese, Japanese and Korean. *Tiered Numbers* writes 1.1 and 1.2, for legal documents. The rows below set the look, the level and the indents of the labels.

To move an item with its sub-items, drag its bullet in the text, or use the Outline view.

### Columns

The *Layout* tab sets the number of columns, their widths and the space between them, for the section or only for the selected paragraphs. Columns of selected paragraphs are balanced when text follows them. *Insert › Break › Column Break* moves the text after the cursor to the next column. To read the columns from right to left, press <kbd>Ctrl</kbd>+<kbd>/</kbd> and choose *Reverse Column Order*. While you edit the text of a shape or a text box, the tab sets the columns and the *Inside Margin* of that box.

### Text boxes and linked text

*Text Box* in the header bar adds a box of text you can place anywhere. To make text run from one box to another, select a box and click the circle on its edge, then click the next box: the boxes of a thread show their order, and the text flows through them as it grows.

## Images, shapes and other objects

Pictures, shapes, drawings, sound, movies and 3D objects, and how text wraps around them.

Objects either float on the page, where you drag them and the text wraps around them, or sit in the line of the text and move with it. In the *Arrange* tab, *Inline with Text*, under *Text Wrap*, chooses the second.

You can reach them without the pointer. <kbd>Shift</kbd>+<kbd>F4</kbd> selects the next object, also from the text. Then <kbd>Tab</kbd> goes to the one after it, the arrows move it, and <kbd>Enter</kbd> goes into a group or into the text of a box. A screen reader finds each object on its page, with its description.

### Shapes

*Shape* in the header bar opens the library of shapes, with more than a thousand drawings in sixteen categories and a search that finds them by name. The shapes you used last come first, in *Suggestions*. Shapes you save with *Save to My Shapes*, one or several at a time, go to *My Shapes*, at the end. From the same place, *Pen* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>) draws your own shape point by point, *Drawing* draws freehand, and *Connection Line* joins two objects with a line that follows them.

[<img src="clips/en/writer/shape.webp" width="640" alt="A star from the library, dragged into the text, which wraps around it, and given another style." />](clips/en/writer/shape.mp4)  
*A star from the library, dragged into the text, which wraps around it, and given another style.*

With the pen, each click adds a corner, and a drag makes a curve. A click on the first point closes the shape, <kbd>Esc</kbd> leaves it open, and <kbd>Delete</kbd> takes the last point back. To go on with an open shape, select it, choose *Pen* and click one of its ends. *Curves Default to Bézier*, in *Preferences*, gives the curves handles that you drag.

Double-click a shape to type text in it. Double-click its border, or choose *Make Editable*, to edit its points: drag a point to move it, double-click it to change between a corner and a curve, and drag the small point in the middle of a line to add one. The context menu of a point splits, joins and closes the path. The green points of a shape change its corners, its number of points or sides, and the tail of a balloon, which you can drag to any side. Several shapes can be combined with *Unite*, *Intersect*, *Subtract* and *Exclude*. The *Style* tab sets the fill (colour, gradient or picture), the stroke, including the artistic lines of Pages, the shadow, the reflection and the opacity.

### Pictures

*Media* in the header bar, or <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>, adds a picture, a movie or a sound. You can also drop a file on the page. Desk Writer takes PNG, JPEG, GIF, TIFF, HEIC, SVG (kept as vectors) and PDF.

- Adjust. The *Image* tab has *Exposure*, *Saturation* and *Enhance*; *Adjust Image* opens a window with the other adjustments: the levels under the histogram of the picture, brightness, contrast, highlights, shadows, sharpness, noise, temperature and tint. *Reset Image* takes them all off.
- Mask. *Edit Mask* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>M</kbd>), or a double click on the picture, shows on the page which part of it shows. Drag the handles to change the mask, or press *Move the Image* in the bar below to move the picture under it, and set its size with the slider. *Done* ends it, and *Reset Mask* shows the whole picture again.
- Mask with a shape. *Mask with Shape* crops the picture to a star, an oval or another shape, whose green points still work. With a picture and a shape selected, *Mask with Selection* uses that shape.
- Instant Alpha. Drag over a colour of the picture to make it transparent, such as the sky behind a building. *Reset*, in the bar below the picture, brings the colours back.
- Description. Type what the picture shows, for those who use a screen reader. It is kept when you save and export.
- Image gallery. *Insert › Image Gallery* holds several pictures in one place, with a caption for each. Drop pictures on it, or click its *+* button. While it is selected, the arrows and the dots go through the pictures. Double-click it to size the picture in the frame with the slider and drag it to its place, then click *Done*. The *Gallery* tab lists them: click one to show it, drag it to another place, and use *+* and *−* to add pictures or take out the one shown.

### Sound, movies and 3D objects

Movies and sounds play in the document. Select a movie and click the round button in its middle to play it where it is, and click it again to pause it. A sound is a round button itself: once it is selected, a click plays it and the next one pauses it. The *Movie* tab, or the *Sound* tab, has the same controls, with *Rewind* and *Fast Forward*, sets the volume, repeats them, and opens *Edit Movie*, which trims with two handles or with typed times and chooses the poster frame; *Record Audio* records from your microphone. In its window, drag the two handles to choose a part of the recording, then press *Trim* to keep only that part, *Delete* to take it out, or *Record Again* to record it anew. *Edit Recording*, in the *Sound* tab, opens the same window later. A 3D object (USDZ, glTF or OBJ) can be turned with the pointer and plays its animation.

### Text wrap

In the *Arrange* tab, *Text Wrap* chooses how text flows around a floating object: *Automatic* puts it on both sides of a narrow object and above and below a wide one; you can also choose one side, both sides, above and below, or none, set the space around the object, and make the text follow its outline or its box.

### Arranging objects

- Drag an object to move it, and its handles to resize it; hold <kbd>Shift</kbd> to keep its proportions. The arrow keys nudge it.
- Guides show while you drag, to line objects up with the page and with each other. Drag from the ruler to add a guide of your own.
- The *Arrange* tab sets the exact size and position, the rotation, and flips; it aligns and distributes several objects.
- With several objects selected, or text whose parts differ, a control whose value they do not share says *Different Values* or shows “…”. What you choose or type there goes to all of them, and each keeps the rest of its look.
- Bring an object forward or send it back with <kbd>Ctrl</kbd>+<kbd>\]</kbd> and <kbd>Ctrl</kbd>+<kbd>\[</kbd>; group objects with <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>G</kbd>, and lock one with <kbd>Ctrl</kbd>+<kbd>L</kbd> so that it is not moved by mistake.
- Any object can have a title and a caption, set in its Style tab and edited on the page.

## Tables

Tables of text and numbers, with formulas, sorting and conditional highlighting.

### Adding a table

#### To add a table

1.  Press *Table* in the header bar.
2.  Click a type of table: with headers, basic, plain or with sums. The dots at the foot show them in other styles. The table is added with its first cell ready for typing.
3.  Type, and press <kbd>Tab</kbd> to go to the next cell. At the end of the last row, <kbd>Tab</kbd> adds a row. <kbd>Enter</kbd> starts a new line in the cell, and <kbd>Ctrl</kbd>+<kbd>Enter</kbd> leaves its text.

[<img src="clips/en/writer/table.webp" width="640" alt="A table with headers and a formula that multiplies two cells." />](clips/en/writer/table.mp4)  
*A table with headers and a formula that multiplies two cells.*

To make a new table from part of another, select its cells and drag them out onto the page; hold <kbd>Alt</kbd> while you drag them within a table to copy them.

### Rows, columns and cells

The *Table* tab sets the number of header rows, header columns and footer rows, repeats the header rows on each page, alternates the colour of rows, shows the table's title, and turns the table from right to left. *Row Height* and *Column Width* set the size of the selected rows and columns, and *Fit* beside each one fits it to what the cells hold. Rows grow with their text. Turn *Resize Rows to Fit Cell Contents* off to keep their height, and text that does not fit is cut, with a small + in the corner of the cell. <kbd>Alt</kbd> with an arrow key adds a row or column on that side. Merge selected cells, or split them, from the menu of the cells. *Lock* keeps a table from changes.

Select a cell and the table shows letters over its columns and numbers beside its rows. Click one to select the whole column or row, and drag a selected one to move it. Drag the edge between two letters or two numbers to resize, or double-click it to fit what the cells hold. The round buttons at the corners add a row, a column or both with a click, or as many as you drag over. The first one selects the table and moves it. The white dots on the selected cells extend the selection, and the yellow one fills the cells beside them. A right click on a letter, a number or a round button opens its own menu.

With cells selected, <kbd>Alt</kbd>+<kbd>Delete</kbd> deletes their rows and <kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>Delete</kbd> their columns. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Enter</kbd> selects the whole rows, and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>Enter</kbd> the whole columns. <kbd>Ctrl</kbd> with an arrow key goes to the first or the last cell with something in it on that side, and <kbd>Shift</kbd> takes the selection along. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>M</kbd> merges the cells. The menu of the cells fills them from their first row or column, or from the ones beside them. *Search Commands* also finds *Fit Width to Content*, *Fit Height to Content* and the two that make rows and columns even.

### Cell formats

The *Cell* tab sets the format of the numbers: number, currency, percentage, fraction, scientific, date and time, duration, or a custom format of your own, as well as the borders and fill of the cells. *Conditional Highlighting* colours cells by their value, such as negative numbers in red.

The *Text* tab, and the keys of bold, italic, underline and alignment, change the text of all the selected cells. Text starts at the left and numbers end at the right until you choose an alignment; <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>U</kbd> goes back to that. The tab has the paragraph and character styles, the font and its effects, the spacing, the indents, the tab stops and the border and background of the text, its vertical place in the cell, and *Inside Margin*, the room around it. With the whole table selected, it changes every cell. To change only a part of the text of a cell, double-click the cell and select that part: it takes the same looks, a link, a page number and special characters, and <kbd>Ctrl</kbd>+<kbd>Tab</kbd> puts a tab there. The text of a cell takes lists too, from *Bullets & Numbering* or by typing `1.` and a space. Misspelled words are underlined in the cells as in the rest of the document. <kbd>Esc</kbd> leaves the text as it was.

### Formulas

A cell that starts with <kbd>=</kbd> holds a formula. Click other cells to add them to it, or type their names, such as `B2`. While you edit a formula, *Functions* takes the place of the Inspector: it has the functions by category, a search and the help of each one, with an example. *Insert Function* puts one in the formula with its arguments to fill: type over the one selected or click a cell, and a comma goes to the next. The names of functions are also suggested as you type them; <kbd>Tab</kbd> takes the one marked. They have their names in the language of the interface, and the English names work too. In a document whose numbers have a decimal comma, a semicolon goes between the arguments. <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F3</kbd> goes to the search of the functions. A formula that gives several values, such as `=SORT(A2:A9)`, fills the empty cells beside it, and shows `#SPILL!` when one of them has something. Drag the handle of a cell to fill the cells beside it, and use *Sort* to order the rows by a column.

## Charts

Charts from your data, in two and three dimensions.

#### To add a chart

1.  Press *Chart* in the header bar, choose *2D*, *3D* or *Interactive*, and click a type of chart. The dots at the foot show it in other colours. Hold Alt while you click to draw the chart on the page with a drag.
2.  To change the type later, press *Chart Type* in the Chart tab.
3.  Press *Edit Data* below the chart, or double-click the chart, to type its data in a table under the document. The chart changes as you type.

[<img src="clips/en/writer/chart.webp" width="640" alt="A chart added from the header bar, then given other chart styles." />](clips/en/writer/chart.mp4)  
*A chart added from the header bar, then given other chart styles.*

Desk Writer draws column, bar, line, area, pie, donut, scatter, bubble and radar charts, stacked or not, in 2D and 3D, and interactive charts that step through their data with a slider. The tabs of the Inspector set the rest. Click a series or a slice of the selected chart to change it alone. Hold *Ctrl* and click to take more of them, press *Ctrl+A* for all, and *Esc* to go back to the whole chart. Drag a chosen slice of a pie to pull it out. Click the title or the legend to choose it: it gets tabs of its own, with its font, its background and its shadow. Drag the chosen legend to move it, or drag one of its handles to change its width. Click the labels of an axis, its name, the values of a series or the words of a reference line, and the *Labels* tab changes those alone. Click error bars, a trendline or a reference line to change its stroke and its shadow. *Delete* takes away the part you chose.

The table of the data has the names in its first row and first column, and a sample of the color of each series beside its number. *Rows as Series* and *Columns as Series* say which of them the series are. Type after the data to add a series or a category, or paste cells from a spreadsheet. The arrow beside a number or a letter has the commands that add and delete rows and columns, and a drag takes them to another place. *Esc* closes the table.

- *Chart*: the style, title, legend, the background, the border and the shadow. Bars have gaps and rounded corners, a radar has the shape of its grid, and a 3D chart has its light, its depth and its angle. *Chart Font* sets the text of the whole chart, or of the part that *Text Of* names, with its font, size, style and colour. *Chart Colors* has sets of colours, gradients and textures for all the series, and the chart shows each while the pointer is over it. A colour dragged from there onto a series, or onto a slice, goes to that one alone.
- *Axis*: the buttons at the top choose the axis. Each has its name, its line, the scale with the minimum and the maximum, the format and the angle of the labels, the gridlines and the tick marks. *Add Reference Line* marks the average, the median, the minimum, the maximum or a value of yours.
- *Series*: the list at the top chooses one series, or all of them. They have value labels with their format and their place, the sums of a stack, symbols, lines that join the points, trendlines and error bars. A row says *Different Values* while the series differ, and a new value goes to all of them.
- *Wedges* of a pie and *Segments* of a donut, in place of the last two: the names and the values of the slices, how far the labels are, the lines that lead to them, how far a wedge is pulled out, and the angle. A donut has the size of its hole too.
- *Style*: shows while you have series or slices chosen, with the list or with a click, and changes only those. It has the fill, with a color, a gradient or a picture, the outline, the symbols, the line that joins the points, and the shadow.

Double-click the title of a chart, the name of an axis, a trendline or a reference line to type over it. Return keeps the text, and Escape leaves it as it was.

## Mail merge

One letter, envelope or label for each person of a list.

#### To merge a document with a list

1.  Put a field for each piece of data where it goes, with *Insert › Field › Mail Merge Field*: the name, the address, or any column of your list. Sender fields take your own details.
2.  In the Document tab, under *Mail Merge*, choose the source: a spreadsheet, or a group of your GNOME contacts.
3.  Turn on *Preview* to see the data of each record in the document, with arrows to step through them.
4.  Press *Merge*. A new document holds one copy for each record, ready to print or export.

The envelopes of *Stationery*, in the template chooser, come with the fields of the sender and the recipient in place.

## Printing and exporting

Paper, PDF, Word and EPUB.

### Printing

Choose *Main Menu › Print* (<kbd>Ctrl</kbd>+<kbd>P</kbd>). The print dialog of GNOME opens on the paper of the document, with a tab of its own that chooses whether to print the comments and the page backgrounds. To print only some pages, select them in the sidebar and choose *Selection*.

### Exporting

Open *Main Menu › Export To* and choose the format. The dialog has a tab for each one, so you can still change it there:

- **PDF**, for a document that looks the same everywhere. Choose the image quality, whether to include the comments, and a password to open it. Links, bookmarks and the table of contents become links of the PDF, and the headings its outline. The PDF is marked for screen readers, which read its headings, lists, tables and the descriptions of its pictures. *Advanced Options › Accessibility* changes that.
- **Word**, for people who use Microsoft Word, with a password if you want one. Shapes and text boxes stay editable where Word has them, and so do charts.
- **EPUB**, for a book that e-readers flow to their screens, or with a fixed layout that keeps the pages. Set the title, author, cover, category and language.

[<img src="clips/en/writer/export.webp" width="640" alt="Export To › PDF from the main menu, with its options." />](clips/en/writer/export.mp4)  
*Export To › PDF from the main menu, with its options.*

### Reducing the size of a document

A document with many pictures and movies can grow large. *Main Menu › Reduce File Size* makes large pictures smaller, removes the parts of trimmed movies and sounds that do not play, and encodes movies again in the size you choose. It shows the size the file will have, and can reduce a copy instead. The next time, it opens with the choices you made.

### Changing the kind of document

*Main Menu › Convert to Page Layout* turns a word processing document into a page layout one, with its text in text boxes; *Document Body*, in the Document tab, turns it back.

## Templates of your own

Start your documents from your own designs.

#### To make a template

1.  Make a document with the styles, the pages and the objects you want every new document to have.
2.  To mark where people type or drop their own pictures, select a text box, a shape or a picture and turn on *Placeholder* in its tab. A click on a text placeholder selects all its text, so that typing replaces it.
3.  Choose *Main Menu › Save as Template*. Add it to *My Templates*, where the template chooser shows it, or save it as an `.ott` file to share.

In the template chooser, the menu of a template of yours renames or deletes it. In Preferences, *For New Documents* can start every new document from it.

## Languages and accessibility

Writing in any language, and using Desk Writer with a screen reader or the keyboard alone.

### Language and region

*Main Menu › Language and Region* sets the language and region of the document, which decide how dates, times, numbers and amounts are written. An example shows the result before *Done*. Choose the language first: its regions are listed below it, and *Other Regions* has the rest of the world by continent. With *System*, the document follows the system of who opens it. The *Language* of the text, in the Style tab, sets the dictionary that checks it. The interface of Desk Writer is translated into 40 languages, and follows the language of your desktop.

### Right to left

For Arabic, Hebrew, Persian and other languages written from right to left, select the paragraphs and press *Right to Left* beside the alignments. Lists take their labels on the right, and the arrow keys go the way the text reads. A table whose first column is on the right is set with *Right to Left* in its Table tab. In these languages the window itself is mirrored.

### Vertical text, phonetic guides and emphasis marks

For Chinese, Japanese and Korean written in columns, turn on *Vertical Text* in the Document tab: lines run from top to bottom and from the right of the page to the left. To show how a word reads above it, select it and choose *Phonetic Guide* from its context menu. Desk puts the first reading it suggests over the word, in hiragana, katakana, Latin letters or zhuyin. Click another one, or type your own. *Remove Phonetic Guide* takes it away. For one text box or shape only, select it and turn on *Vertical Text* in its Text tab. *Emphasis Marks*, in the Style tab, puts a dot, a sesame or a circle by each character.

### Screen reader and keyboard

Desk Writer works with Orca, the screen reader of GNOME. Orca reads the text, the cells of tables and the selected objects with their descriptions, and says comments and tracked changes with their authors as the cursor comes into them. Every control of the window has a name.

Every command can be reached from the keyboard: <kbd>F10</kbd> opens the Main Menu, <kbd>Ctrl</kbd>+<kbd>/</kbd> searches the commands, <kbd>Shift</kbd>+<kbd>F10</kbd> opens the menu of the text or object, and <kbd>Ctrl</kbd>+<kbd>?</kbd> lists the shortcuts.

## Keyboard shortcuts

The keys of the most common tasks. Desk Writer follows the shortcuts of GNOME where they differ from those of iWork.

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>N</kbd>                                                             | New document                               |
| <kbd>Ctrl</kbd>+<kbd>O</kbd>                                                             | Open a document                            |
| <kbd>Ctrl</kbd>+<kbd>S</kbd>                                                             | Save, and keep a version                   |
| <kbd>Ctrl</kbd>+<kbd>P</kbd>                                                             | Print                                      |
| <kbd>Ctrl</kbd>+<kbd>W</kbd>                                                             | Close the document                         |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> | Undo and redo, with the name of the change |
| <kbd>Ctrl</kbd>+<kbd>B</kbd> <kbd>I</kbd> <kbd>U</kbd>                           | Bold, italic, underline                    |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>8</kbd>                                          | Apply the style of the key                 |
| <kbd>Ctrl</kbd>+<kbd>&gt;</kbd> / <kbd>Ctrl</kbd>+<kbd>&lt;</kbd> | Make the text bigger or smaller |
| <kbd>Ctrl</kbd>+<kbd>[</kbd> / <kbd>Ctrl</kbd>+<kbd>]</kbd> | Decrease or increase the indent |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>-</kbd> | Superscript and subscript |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>[</kbd> / <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>]</kbd> | Tighten or loosen the character spacing |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>&#124;</kbd> | Justify the paragraph |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd> | Nonbreaking space |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>C</kbd> / <kbd>V</kbd>                       | Copy and paste a style                     |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> / <kbd>Ctrl</kbd>+<kbd>H</kbd>                      | Find, and replace                          |
| <kbd>Ctrl</kbd>+<kbd>G</kbd>                                                             | Find next                                  |
| <kbd>Ctrl</kbd>+<kbd>;</kbd>                                                             | Next misspelled word                       |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd>                                        | Add a comment                              |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd>                                        | Highlight                                  |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>                                          | Choose an image, movie or sound            |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>                         | Draw with the pen                          |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd>                                          | Insert an equation                         |
| <kbd>Ctrl</kbd>+<kbd>.</kbd>                                                             | Emoji and special characters               |
| <kbd>Shift</kbd>+<kbd>Enter</kbd>                                                        | Line break                                 |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd>                                                         | Page break                                 |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>I</kbd>                                          | Show or hide the Inspector                 |
| <kbd>F9</kbd>                                                                                | Show or hide the sidebar                   |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd>                                        | Show the styles in the sidebar             |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>                                        | Screen View                                |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd>                                        | Show invisibles                            |
| <kbd>F11</kbd>                                                                               | Full screen                                |
| <kbd>Ctrl</kbd>+<kbd>/</kbd>                                                             | Search the commands                        |
| <kbd>Ctrl</kbd>+<kbd>?</kbd>                                                             | All the keyboard shortcuts                 |
| <kbd>F1</kbd>                                                                                | Help                                       |

[Back to the wiki home](Home.md)

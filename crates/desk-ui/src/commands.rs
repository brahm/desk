// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The register of commands (B-168): each command written once, with its
//! name, its label in the menus, the name iWork gives it, its keys and the
//! section of the Keyboard Shortcuts dialog it is in. The keys of the app,
//! the dialog, the menus and Search Commands are made from it. The
//! commands of every app are here; an app adds its own through its
//! profile.

use gtk::gio;
use gtk::glib::translate::IntoGlib;

use crate::i18n::{n_, tr, without_mnemonic};
use crate::profile::{ContainerKind, Profile};

/// The sections of the Keyboard Shortcuts dialog, in their order, as the
/// mockup `*/85-shortcuts` draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The documents, the windows and the app.
    Windows,
    /// The panes and the view.
    Panes,
    /// Text, and the editing of what is selected.
    Text,
    /// The objects on a page or a sheet.
    Objects,
    /// What the documents of the app hold: pages, sheets or slides. Its
    /// title is that of the container of the profile.
    Container,
}

impl Section {
    /// The sections, in the order the dialog shows them.
    pub const ALL: [Section; 5] = [
        Section::Windows,
        Section::Panes,
        Section::Text,
        Section::Objects,
        Section::Container,
    ];
}

/// What an app must have for a command to be in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// Nothing: every app has it.
    Nothing,
    /// Documents saved to files.
    Files,
    /// No files yet: the app starts a new document in a tab.
    NoFiles,
    /// The pages or the slides of a document, which a spreadsheet does not
    /// have: their views, breaks, notes and tracked changes, and the
    /// commands that come to a spreadsheet in a later phase.
    Pages,
    /// A document of text in pages, which a presentation and a
    /// spreadsheet are not: its views and its layout.
    Words,
    /// A guide, which F1 opens.
    Guide,
    /// The slides of a presentation.
    Slides,
}

/// What is selected, and what the document has, that a command can need
/// (B-168 AC-9). The window makes it from the document in sight each time
/// the selection or the document changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The cursor is in text: in the body, or in a text box, a header or
    /// a note being edited.
    pub in_text: bool,
    /// Text is selected.
    pub text: bool,
    /// It is of the body.
    pub body_text: bool,
    /// The objects selected.
    pub objects: usize,
    /// The groups among them.
    pub groups: usize,
    /// The locked ones among them.
    pub locked: usize,
    /// The clipboard holds something to paste.
    pub clipboard: bool,
    /// Cells were copied, and whether some of them have a formula.
    pub copied_cells: Option<bool>,
    /// Cells are marked to move.
    pub marked_cells: bool,
    /// The document has comments or tracked changes.
    pub comments: bool,
    /// A tracked change is at the selection.
    pub change: bool,
    /// The pages of the document.
    pub pages: u32,
    /// The page templates are being edited as pages.
    pub templates: bool,
    /// The selected text, the cursor or the object is on a link.
    pub link: bool,
    /// The selected text has a merge field.
    pub merge_text: bool,
    /// The selected text has phonetic guide text.
    pub phonetic: bool,
    /// The selected text has characters with a form of full width.
    pub widens: bool,
    /// The selected text has characters with a form of half width.
    pub narrows: bool,
    /// The text goes through columns side by side.
    pub in_columns: bool,
    /// The selected object is a text box.
    pub text_box: bool,
    /// It is in a thread of linked text boxes.
    pub thread: bool,
    /// The shapes among the objects selected, not counting lines.
    pub shapes: usize,
    /// The lines among them, with the connection lines.
    pub lines: usize,
    /// The shapes of several parts among them.
    pub compound: usize,
    /// The points of shapes selected, while they are edited.
    pub points: usize,
    /// They are two ends that Join joins.
    pub joins: bool,
    /// Divide Path can cut the path at one of them.
    pub splits: bool,
    /// Close Path can close the path of one of them.
    pub closes: bool,
    /// The connection lines among the objects selected.
    pub connections: usize,
    /// The images among them, and the masked images.
    pub images: usize,
    /// The masked images among them.
    pub masked: usize,
    /// The images among them with colors taken out.
    pub cleared: usize,
    /// The movies and the sounds among them.
    pub media: usize,
    /// The sounds among them.
    pub sounds: usize,
    /// The equations among them.
    pub equations: usize,
    /// The text of a text box or of a shape is being edited.
    pub box_text: bool,
    /// The objects among them that can be flipped: not charts, tables,
    /// image galleries or sounds.
    pub flippable: usize,
    /// The objects among them with a look that Copy Style takes: not
    /// groups, tables, equations or image galleries.
    pub styled: usize,
    /// The objects among them in a line of the text and not locked.
    pub inline: usize,
    /// The objects among them that move with the text, those in its lines
    /// too, and are not locked, which cannot be locked.
    pub with_text: usize,
    /// They are inside a group, which keeps their lock.
    pub inside: bool,
    /// They are all the objects of a group, which are grouped already.
    pub entire: bool,
    /// No object that the selection could pass is in front of it.
    pub front: bool,
    /// No object that the selection could pass is behind it.
    pub back: bool,
    /// The tables among the objects selected.
    pub tables: usize,
    /// The charts among them.
    pub charts: usize,
    /// The unlocked ones among these.
    pub chart_data: usize,
    /// How many of them have more data than a table holds.
    pub large_charts: usize,
    /// The document is a text, and no spreadsheet or presentation.
    pub writes: bool,
    /// The rows and the columns of the cells selected, none without.
    pub rows: u32,
    /// See `rows`.
    pub columns: u32,
    /// The cells selected are of every row: they take whole columns.
    pub every_row: bool,
    /// They are of every column.
    pub every_column: bool,
    /// They are headers, or a footer, that cannot be as many more.
    pub rows_full: bool,
    /// See `rows_full`.
    pub columns_full: bool,
    /// The table selected, or whose cells are, has header rows.
    pub header_rows: bool,
    /// It has header columns.
    pub header_columns: bool,
    /// A cell of the first row of the cells selected holds something,
    /// which Autofill Down copies.
    pub fill_down: bool,
    /// A cell of their first column holds something, which Autofill
    /// Right copies.
    pub fill_right: bool,
    /// A cell of their last row holds something, which Autofill Up copies.
    pub fill_up: bool,
    /// A cell of their last column holds something, which Autofill Left
    /// copies.
    pub fill_left: bool,
    /// There is a row above them.
    pub row_above: bool,
    /// There is a column before them.
    pub column_before: bool,
    /// One of them holds something.
    pub filled: bool,
    /// The cells selected are one merged cell.
    pub merged: bool,
    /// The cells selected are one cell, or the one that others were merged
    /// into.
    pub one_cell: bool,
    /// That cell shows the mark of an error or of a warning.
    pub has_message: bool,
    /// The cells selected are one cell, with room to split into rows.
    pub split_rows: bool,
    /// The same into columns.
    pub split_columns: bool,
    /// There are merged cells among them.
    pub merges: bool,
    /// Their rows, or those of the table for one row, can be sorted.
    pub sorts: bool,
    /// They are in more than one place.
    pub scattered: bool,
    /// The arrows can fill others from them.
    pub autofills: bool,
    /// The document has a merge field of a recipient.
    pub merge_fields: bool,
    /// The text at the selection sets attributes over its character
    /// style, or over none.
    pub text_overrides: bool,
    /// An object with text is selected.
    pub object_text: bool,
    /// A change of the look of the text is for whole cells, those selected or
    /// all of a table.
    pub cells_look: bool,
    /// The text selected, or that of the objects, has an indent to lose.
    pub indented: bool,
    /// Objects of different kinds are selected, whose pane is Arrange
    /// (OBJ-30).
    pub mixed: bool,
    /// Previous and Next go through the pages, and not the sections, the
    /// notes or another place of Navigate By.
    pub by_page: bool,
    /// The page in sight is no longer as its page template has it.
    pub left_template: bool,
    /// Whether nothing is selected on a sheet or a slide.
    pub surface: bool,
    /// The page in sight has guides fixed on it.
    pub guides: bool,
    /// Copy Guides took guides.
    pub copied_guides: bool,
    /// Copy Style took a look that fits what is selected.
    pub copied_look: bool,
}

/// What must hold for a command to run, over the [`State`] (B-168 AC-9).
/// The rows of the survey of Pages 16.0 whose place starts with "Menu
/// state" are the reference (AC-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Text or objects are selected: Cut and Copy.
    Selection,
    /// A text box is selected, or the text of one or of a shape is being
    /// edited: Define as Text Placeholder.
    TextPlaceholder,
    /// Images, movies or sounds and nothing else are selected: Define as
    /// Media Placeholder.
    MediaPlaceholder,
    /// Text is selected: the case commands, Highlight.
    Text,
    /// Text with no merge field, an object, or cells with text are selected,
    /// or a link is at the cursor: Add Link, which edits the link that is
    /// there.
    Link,
    /// There is a link: Edit Link and Remove Link.
    OnLink,
    /// The cursor is in text: the breaks, the fields, the notes.
    InText,
    /// The cursor is in a text that has columns, and not in a cell.
    OnPage,
    /// The cursor is in text, that of a cell too, and whole cells are not
    /// selected: the numbers of pages (B-317-text-of-cells AC-16).
    AtCursor,
    /// The cursor is in text, one object but a table is selected, or
    /// nothing is on a sheet or a slide: Comment.
    Anchor,
    /// The clipboard holds something: Paste.
    Clipboard,
    /// Cells were copied and some of them have a formula: Paste Formula
    /// Results.
    CopiedFormulas,
    /// Cells were copied and cells are selected: Copied Rows and Copied
    /// Columns.
    CopiedCells,
    /// Cells are marked to move and others are selected: Move.
    MarkedCells,
    /// An object is selected.
    Object,
    /// A text box is selected, or the text of a box or a shape is being
    /// edited: Set as Default Text Box Appearance.
    TextBox,
    /// A text box in no thread, and not locked, is selected: Start Thread.
    Unlinked,
    /// A text box in a thread is selected: Select All Text Boxes in the
    /// Thread.
    Linked,
    /// It is not locked too: Layout Order.
    Thread,
    /// No object is selected and the page templates are not being
    /// edited: Section Break.
    Break,
    /// An object could pass one in front of it: Bring Forward.
    Forward,
    /// An object could pass one behind it: Send Backward.
    Backward,
    /// An object that can be flipped is selected.
    Flip,
    /// One shape and nothing else is selected: Smooth Path.
    Shape,
    /// Two shapes or more and nothing else are selected: Unite Shapes.
    Shapes,
    /// Shapes and nothing else are selected: Make Editable, Reset Text
    /// and Object Handles.
    OnlyShapes,
    /// Points of a shape are selected: Make Sharp Point.
    Points,
    /// Two ends of open paths of a shape are selected: Join.
    Join,
    /// A point that a path can be cut at is selected: Divide Path.
    Split,
    /// A point of an open path is selected: Close Path.
    Close,
    /// A shape of several parts is selected: Break Apart.
    Compound,
    /// A connection line is selected: Change Line Type.
    Connection,
    /// One image and nothing else is selected: Mask with Shape.
    Image,
    /// One movie and nothing else is selected: Replace Movie….
    Movie,
    /// One equation and nothing else is selected: Edit Equation….
    EditEquation,
    /// One chart that may change.
    ChartData,
    /// One that may change, with data that a table holds: Edit Chart Data.
    ChartTable,
    /// One chart and nothing else is selected: Copy as PDF.
    Chart,
    /// A chart that may change is among the objects selected: Chart Type.
    Charts,
    /// One image, or an image and a shape that can become its mask, are
    /// selected: Edit Mask.
    Mask,
    /// A masked image is selected: Reset Mask.
    Masked,
    /// An image that Instant Alpha took colors out of is selected: Restore
    /// Colors.
    Cleared,
    /// Cells less than a whole row or column, more than one, or one
    /// merged cell are selected: Merge Cells, which unmerges that cell.
    Merge,
    /// Cells of more than one row, the first holding something, are
    /// selected: Autofill Down.
    FillDown,
    /// Cells of more than one column, the first holding something, are
    /// selected: Autofill Right.
    FillRight,
    /// The same with their last row: Autofill Up.
    FillUp,
    /// The same with their last column: Autofill Left.
    FillLeft,
    /// Cells with a row above them are selected: Autofill from Row Above.
    FillAbove,
    /// Cells with a column before them are selected: Autofill from Column
    /// Before.
    FillBefore,
    /// Merged cells are among those selected: Unmerge Cells.
    Unmerge,
    /// Cells of one table are selected, all together: the quick formulas.
    OneRange,
    /// One cell is selected: Edit Cell as Formula.
    OneCell,
    /// One cell with an error or a warning is selected: Show Formula Message.
    FormulaMessage,
    /// One cell with room for two halves of a line is selected: Split into
    /// Rows.
    SplitRows,
    /// One cell with room for two halves of a letter is selected: Split into
    /// Columns.
    SplitColumns,
    /// Cells that hold something, or a table, are selected: the row and the
    /// column as large as what they hold.
    Filled,
    /// Cells of more than one row, or a table, are selected: Distribute
    /// Rows Evenly.
    ManyRows,
    /// Cells of more than one column, or a table, are selected: Distribute
    /// Columns Evenly.
    ManyColumns,
    /// A table and nothing else is selected, or its cells: its direction, a
    /// new row, a new column.
    Table,
    /// Cells of a table are selected, or the cursor is in one: the
    /// commands of rows, columns and cells. Off elsewhere, so that Option
    /// and an arrow copy a selected object, as in Pages (OBJ-22).
    Cells,
    /// Text of the body is selected: Convert Text to Table.
    BodyText,
    /// As `Table`, and the table is not locked, nor in a group: Convert Table
    /// to Text.
    TableToText,
    /// The rows of the cells selected can be sorted: Sort (T095).
    Sorts,
    /// Cells of a table are selected in one place, with something to fill
    /// others with when they are whole rows or columns.
    Autofill,
    /// A table is selected, or cells of it and not of every row: Add Row
    /// Above.
    RowsAbove,
    /// A table is selected, or cells of it: Add Row Below.
    RowsBelow,
    /// The same for the columns: Add Column Before and After.
    MoreColumns,
    /// The table selected, or whose cells are, has header rows: Freeze
    /// Header Rows.
    HeaderRows,
    /// It has header columns: Freeze Header Columns.
    HeaderColumns,
    /// Cells are selected, and not of every row: Delete Row.
    Rows,
    /// Cells are selected, and not of every column: Delete Column.
    Columns,
    /// The text of cells is what a change of its look is for: Auto-Align
    /// Table Cell.
    CellsLook,
    /// One object is selected: New Style from Selection, as Create Style
    /// of Pages makes the style of one object.
    One,
    /// Two objects or more are selected, and no sound, which no group
    /// takes: Group.
    Objects,
    /// Three objects or more are selected: Distribute Objects, as two
    /// have nothing between them to move.
    Spread,
    /// A group is selected: Ungroup.
    Group,
    /// An object that is not locked and does not move with the text is
    /// selected: Lock.
    Unlocked,
    /// A locked object is selected: Unlock.
    Locked,
    /// A tracked change is at the selection: Accept and Reject Change.
    Change,
    /// The page in sight has guides fixed on it: Clear All Guides.
    Guides,
    /// Copy Guides took guides: Paste Guides.
    CopiedGuides,
    /// The cursor is in text, cells are selected, or one object with a
    /// look: Copy Style.
    Look,
    /// Copy Style took a look that fits what is selected: Paste Style.
    CopiedLook,
    /// The document has comments or changes to go to.
    Comments,
    /// The document has more than one page to go to.
    Pages,
    /// As `Pages`, while Previous and Next go through the pages.
    Step,
    /// Reapply Page Template would put something back on the page.
    Template,
    /// A table alone, with none of its cells, or a chart is not what is
    /// selected, nor cells on a sheet or a slide: Equation, which goes
    /// beside any other object (NS-0300, KS-1403, KS-1404, PS-3286).
    Equation,
    /// The selected text has phonetic guide text to remove.
    Phonetic,
    /// The page templates are not being edited: Image Gallery and Record
    /// Audio, which a template does not take.
    NoTemplates,
    /// The document has a merge field of a recipient: Mail Merge.
    MergeFields,
    /// The text sets attributes over its character style: the + of
    /// Character Styles, which has nothing to keep otherwise.
    TextOverrides,
    /// The cursor is in text, or an object with text is selected: Fonts
    /// and Colors, which open on the rows of the Inspector for that text.
    Letters,
    /// As `Letters`, and not of whole cells, which take no list and have no
    /// columns.
    Lists,
    /// The selected text has characters with a form of full width.
    Widens,
    /// The selected text has characters with a form of half width.
    Narrows,
    /// The text goes through more than one column, side by side: Reverse
    /// Column Order.
    InColumns,
    /// As `Letters`, and no object of another kind: Increase Indent and the
    /// alignment.
    Paragraphs,
    /// Those paragraphs have an indent to lose too: Decrease Indent.
    Indented,
}

impl State {
    /// Whether an image and a shape that can be its mask are what is
    /// selected: Mask with Selection.
    pub fn with_a_shape(&self) -> bool {
        self.objects == 2 && self.images == 1 && self.shapes == 1 && !self.inside
    }

    /// Whether a table is selected, and nothing else nor its cells.
    fn whole_table(&self) -> bool {
        self.tables == 1 && self.objects == 1 && self.rows == 0
    }

    /// Whether cells are selected, and not the text of one.
    fn whole_cells(&self) -> bool {
        self.rows > 0 && self.objects > 0
    }
}

impl When {
    /// Whether it holds in `state`.
    pub fn holds(self, state: &State) -> bool {
        match self {
            When::Selection => state.text || state.objects > 0,
            When::TextPlaceholder => state.text_box || state.box_text,
            When::MediaPlaceholder => {
                state.objects > 0 && state.images + state.media == state.objects
            }
            When::Text => state.text,
            // Off for whole cells, but for one of an older document whose
            // text is all a link.
            When::Link if state.whole_cells() => state.link,
            When::Link => state.link || state.objects > 0 || (state.text && !state.merge_text),
            When::OnLink => state.link,
            When::InText => state.in_text,
            When::OnPage => state.in_text && state.rows == 0,
            When::AtCursor => state.in_text && !state.whole_cells(),
            When::Anchor => {
                state.in_text || state.surface || (state.objects == 1 && state.tables == 0)
            }
            When::Clipboard => state.clipboard,
            When::Object => state.objects > 0,
            When::TextBox => state.text_box || state.box_text,
            When::Unlinked => state.text_box && !state.thread && state.locked == 0,
            When::Linked => state.thread,
            When::Thread => state.thread && state.locked == 0,
            When::Break => state.objects == 0 && !state.templates,
            When::Forward => state.objects > 0 && !state.front,
            When::Backward => state.objects > 0 && !state.back,
            When::Flip => state.flippable > 0,
            When::Shape => state.objects == 1 && state.shapes == 1,
            When::Shapes => !state.inside && state.shapes > 1 && state.shapes == state.objects,
            When::OnlyShapes => state.shapes > 0 && state.shapes == state.objects,
            When::Points => state.points > 0,
            When::Join => state.joins,
            When::Split => state.splits,
            When::Close => state.closes,
            When::Compound => !state.inside && state.compound > 0,
            When::Connection => state.connections > 0,
            When::Movie => state.objects == 1 && state.media == 1 && state.sounds == 0,
            When::EditEquation => state.objects == 1 && state.equations == 1,
            When::ChartData => state.objects == 1 && state.chart_data == 1,
            When::ChartTable => When::ChartData.holds(state) && state.large_charts == 0,
            When::Chart => state.objects == 1 && state.charts == 1,
            When::Charts => state.chart_data > 0,
            // An image takes the place of an equation too, but for one in
            // the line of a text.
            When::Image => {
                state.objects == 1 && (state.images == 1 || state.equations > state.inline)
            }
            When::Mask => {
                state.images == 1
                    && state.locked == 0
                    && (state.objects == 1 || state.with_a_shape())
            }
            When::Masked => state.masked > 0,
            When::Cleared => state.cleared > 0,
            When::Merge => {
                let part = !state.every_row && !state.every_column;
                let many = state.rows > 1 || state.columns > 1;
                !state.scattered && (state.merged || (many && part))
            }
            When::FillDown => state.rows > 1 && state.fill_down && !state.scattered,
            When::FillRight => state.columns > 1 && state.fill_right && !state.scattered,
            When::FillUp => state.rows > 1 && state.fill_up && !state.scattered,
            When::FillLeft => state.columns > 1 && state.fill_left && !state.scattered,
            When::FillAbove => state.row_above && !state.scattered,
            When::FillBefore => state.column_before && !state.scattered,
            When::Unmerge => state.merges,
            When::OneRange => state.rows > 0 && !state.scattered,
            When::OneCell => state.one_cell,
            When::FormulaMessage => state.has_message,
            When::SplitRows => state.split_rows,
            When::SplitColumns => state.split_columns,
            When::Filled => state.filled || state.whole_table(),
            When::ManyRows => state.rows > 1 || state.scattered || state.whole_table(),
            When::ManyColumns => state.columns > 1 || state.scattered || state.whole_table(),
            When::Table => state.rows > 0 || state.whole_table(),
            When::BodyText => state.body_text,
            When::TableToText => When::Table.holds(state) && state.locked == 0 && !state.inside,
            When::Cells => state.rows > 0,
            When::Sorts => state.sorts,
            When::Autofill => state.autofills,
            When::RowsAbove => {
                (state.whole_table() || !state.every_row) && When::RowsBelow.holds(state)
            }
            When::RowsBelow => When::Table.holds(state) && !state.rows_full,
            When::MoreColumns => When::Table.holds(state) && !state.columns_full,
            When::HeaderRows => state.header_rows,
            When::HeaderColumns => state.header_columns,
            // Of a table selected whole, the last one (PS-2238, PS-2239), but
            // never its only one.
            When::Rows => (state.whole_table() || state.rows > 0) && !state.every_row,
            When::Columns => (state.whole_table() || state.columns > 0) && !state.every_column,
            When::CellsLook => state.cells_look,
            When::One => state.objects == 1,
            When::Objects => !state.entire && state.objects > 1 && state.sounds == 0,
            When::Spread => state.objects > 2,
            When::Group => state.groups > 0,
            When::Unlocked => !state.inside && state.objects > state.locked + state.with_text,
            When::Locked => state.locked > 0,
            When::Change => state.change,
            When::Comments => state.comments,
            When::Pages => state.pages > 1,
            When::Step => state.pages > 1 || !state.by_page,
            When::Template => state.left_template,
            When::Guides => state.guides,
            When::CopiedGuides => state.copied_guides,
            When::Look => state.in_text || (state.objects == 1 && state.styled == 1),
            When::CopiedLook => state.copied_look,
            When::CopiedFormulas => state.copied_cells == Some(true),
            When::CopiedCells => state.copied_cells.is_some() && state.rows > 0,
            When::MarkedCells => state.marked_cells && state.rows > 0,
            When::Equation => {
                let table = state.tables == 1 && (state.rows == 0 || !state.writes);
                state.objects != 1 || !(table || state.charts == 1)
            }
            When::Phonetic => state.phonetic,
            When::NoTemplates => !state.templates,
            When::MergeFields => state.merge_fields,
            When::TextOverrides => state.text_overrides,
            When::Letters => state.in_text || state.object_text,
            When::Lists => When::Letters.holds(state) && !state.cells_look,
            When::Widens => state.text && state.widens,
            When::Narrows => state.text && state.narrows,
            When::InColumns => state.in_columns,
            When::Paragraphs => When::Letters.holds(state) && !state.mixed,
            When::Indented => When::Paragraphs.holds(state) && state.indented,
        }
    }
}

/// A command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// The action it runs, with its prefix and its target, as
    /// `win.zoom('in')`; none for keys that a widget handles itself, such
    /// as the arrows in text.
    pub action: Option<&'static str>,
    /// What it does, as the dialog and Search Commands name it; empty when
    /// its label says it.
    pub name: &'static str,
    /// Its label in the menus, with the underline of its access key.
    pub label: Option<&'static str>,
    /// The name iWork 16.0 gives it, when that differs, which Search
    /// Commands finds too.
    pub iwork: Option<&'static str>,
    /// Its keys, as GTK writes them; the first is the one shown first.
    pub keys: &'static [&'static str],
    /// Its section of the dialog.
    pub section: Section,
    /// What the app must have for it.
    pub needs: Needs,
    /// What must hold for it to run; none when nothing selected matters.
    pub when: Option<When>,
}

impl Command {
    /// A command that runs `action`.
    pub const fn run(
        action: &'static str,
        name: &'static str,
        keys: &'static [&'static str],
        section: Section,
        needs: Needs,
    ) -> Self {
        Self {
            action: Some(action),
            name,
            label: None,
            iwork: None,
            keys,
            section,
            needs,
            when: None,
        }
    }

    /// A command of the menus with no key, which its label names.
    pub const fn menu(action: &'static str, label: &'static str) -> Self {
        Self {
            action: Some(action),
            name: "",
            label: Some(label),
            iwork: None,
            keys: &[],
            section: Section::Windows,
            needs: Needs::Nothing,
            when: None,
        }
    }

    /// The command, with its label in the menus.
    pub const fn label(self, label: &'static str) -> Self {
        Self {
            label: Some(label),
            ..self
        }
    }

    /// The command, with the name the dialog and Search Commands give it
    /// when its label alone does not say it, as Page Break under Break.
    pub const fn named(self, name: &'static str) -> Self {
        Self { name, ..self }
    }

    /// The command, in the apps that have what `needs` names.
    pub const fn needs(self, needs: Needs) -> Self {
        Self { needs, ..self }
    }

    /// The command, with keys of its own, in a section of the dialog.
    pub const fn keyed(self, keys: &'static [&'static str], section: Section) -> Self {
        Self {
            keys,
            section,
            ..self
        }
    }

    /// The command, on only when `when` holds (B-168 AC-10).
    pub const fn when(self, when: When) -> Self {
        Self {
            when: Some(when),
            ..self
        }
    }

    /// The command, with the name iWork 16.0 gives it.
    pub const fn iwork(self, name: &'static str) -> Self {
        Self {
            iwork: Some(name),
            ..self
        }
    }

    /// Its name in the language of the interface.
    pub fn title(&self) -> String {
        match (self.name, self.label) {
            ("", Some(label)) => without_mnemonic(&tr(label)),
            (name, _) => tr(name),
        }
    }

    /// Keys that a widget handles, listed in the dialog.
    pub const fn keys(
        name: &'static str,
        keys: &'static [&'static str],
        section: Section,
        needs: Needs,
    ) -> Self {
        Self {
            action: None,
            name,
            label: None,
            iwork: None,
            keys,
            section,
            needs,
            when: None,
        }
    }
}

use Needs::{Files, Guide, NoFiles, Nothing, Pages, Slides, Words};
use Section::{Container, Objects, Panes, Text, Windows};

/// The commands of every app, in the order of their sections.
pub const SHARED: &[Command] = &[
    // Windows.
    Command::run(
        "app.new-document",
        n_("New document"),
        &["<Control>n", "<Control>t"],
        Windows,
        Files,
    )
    .label(n_("_New Document"))
    .iwork(n_("New…")),
    // An app that saves no file yet starts a new document in a tab with
    // Ctrl+N and Ctrl+T.
    Command::run(
        "app.new-tab",
        n_("New document"),
        &["<Control>n", "<Control>t"],
        Windows,
        NoFiles,
    ),
    Command::run(
        "app.new-window",
        n_("New window"),
        &["<Control><Shift>n"],
        Windows,
        Nothing,
    )
    .label(n_("_New Window"))
    .iwork(n_("New…")),
    Command::run(
        "app.open",
        n_("Open a document"),
        &["<Control>o"],
        Windows,
        Files,
    )
    .label(n_("_Open…")),
    Command::menu("app.clear-recent", n_("_Clear List"))
        .named(n_("Clear the list of recent documents"))
        .needs(Files),
    Command::run("win.save", n_("Save"), &["<Control>s"], Windows, Files).label(n_("_Save")),
    Command::run(
        "win.save-as",
        n_("Save As"),
        &["<Control><Shift>s"],
        Windows,
        Files,
    )
    .label(n_("Save _As…")),
    Command::run("win.print", n_("Print"), &["<Control>p"], Windows, Files).label(n_("_Print…")),
    Command::run(
        "win.duplicate",
        n_("Duplicate"),
        &["<Control><Shift>d"],
        Windows,
        Nothing,
    )
    .label(n_("_Duplicate")),
    Command::run(
        "win.properties",
        n_("Document info"),
        &["<Alt>Return"],
        Windows,
        Files,
    )
    .label(n_("Document _Info")),
    // Ctrl+W closes the tab and Ctrl+Shift+W the window, as in GNOME.
    Command::run(
        "win.close",
        n_("Close the document"),
        &["<Control>w"],
        Windows,
        Nothing,
    )
    .label(n_("C_lose")),
    Command::run(
        "window.close",
        n_("Close the window"),
        &["<Control><Shift>w"],
        Windows,
        Nothing,
    )
    .label(n_("Close _Window")),
    Command::run(
        "app.close-all",
        n_("Close all windows"),
        &["<Control><Alt>w"],
        Windows,
        Nothing,
    )
    .label(n_("Close _All Windows")),
    Command::menu("win.move-tab", n_("Move Tab to _New Window")),
    Command::menu("win.merge-windows", n_("_Merge All Windows")),
    // The tabs of Libadwaita take these keys.
    Command::keys(
        n_("Previous or next document"),
        &["<Control>Page_Up", "<Control>Page_Down"],
        Windows,
        Nothing,
    ),
    Command::keys(
        n_("Next or previous document"),
        &["<Control>Tab", "<Control><Shift>Tab"],
        Windows,
        Nothing,
    ),
    Command::keys(
        n_("First to ninth document"),
        &["<Alt>1", "<Alt>9"],
        Windows,
        Nothing,
    ),
    Command::run(
        "app.preferences",
        n_("Preferences"),
        &["<Control>comma"],
        Windows,
        Nothing,
    )
    .label(n_("_Preferences"))
    .iwork(n_("Settings…")),
    Command::run(
        "win.shortcuts",
        n_("Keyboard shortcuts"),
        &["<Control>question"],
        Windows,
        Nothing,
    )
    .label(n_("_Keyboard Shortcuts")),
    Command::run(
        "win.command-search",
        n_("Search commands"),
        &["<Control>slash"],
        Windows,
        Nothing,
    )
    .label(n_("Search _Commands…")),
    Command::run("app.help", n_("Help"), &["F1"], Windows, Guide).label(n_("_Help")),
    Command::keys(n_("Main menu"), &["F10"], Windows, Nothing),
    Command::keys(
        n_("Context menu"),
        &["Menu", "<Shift>F10"],
        Windows,
        Nothing,
    ),
    Command::run("app.quit", n_("Quit"), &["<Control>q"], Windows, Nothing),
    // Panes.
    Command::run(
        "win.sidebar",
        n_("Show the sidebar"),
        &["F9"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.inspector",
        n_("Inspector"),
        &["<Control><Alt>i"],
        Panes,
        Nothing,
    ),
    // Ctrl+` of iWork is dead on some keyboards, as the Brazilian, so
    // Page Up and Page Down do it too, as they change the document with
    // Ctrl (D-102).
    Command::run(
        "win.next-inspector-tab",
        n_("Next tab of the Inspector"),
        &["<Control>grave", "<Control><Alt>Page_Down"],
        Panes,
        Nothing,
    )
    .iwork(n_("Show Next Inspector Tab")),
    Command::run(
        "win.previous-inspector-tab",
        n_("Previous tab of the Inspector"),
        &["<Control>asciitilde", "<Control><Alt>Page_Up"],
        Panes,
        Nothing,
    )
    .iwork(n_("Show Previous Inspector Tab")),
    Command::run(
        "win.styles-drawer",
        n_("Show the styles in the sidebar"),
        &["<Control><Shift>t"],
        Panes,
        Pages,
    )
    .label(n_("_Styles")),
    Command::run(
        "win.colors",
        n_("Show colors"),
        &["<Control><Shift>c"],
        Panes,
        Nothing,
    )
    .label(n_("_Colors…"))
    .when(When::Letters),
    Command::run(
        "win.function-browser",
        n_("Show the functions"),
        &["<Control><Shift>F3"],
        Panes,
        Nothing,
    )
    .iwork(n_("Formulas and Functions Help"))
    .when(When::OneCell),
    Command::run(
        "win.find",
        n_("Find & Replace"),
        &["<Control>f"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.find-replace",
        n_("Replace"),
        &["<Control>h"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.find-next",
        n_("Find next"),
        &["<Control>g"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.find-previous",
        n_("Find previous"),
        &["<Control><Shift>g"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.use-selection-for-find",
        n_("Use selection for Find"),
        &["<Control>e"],
        Panes,
        Nothing,
    )
    .when(When::Text),
    // No key, as in iWork 16.0.
    Command::menu(
        "win.use-selection-for-replace",
        n_("Use Selection for Replace"),
    )
    .when(When::Text),
    Command::run(
        "win.jump-to-selection",
        n_("Jump to the selection"),
        &["<Control>j"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.go-to",
        n_("Go to Page"),
        &["<Control><Shift>j"],
        Panes,
        Pages,
    )
    .iwork(n_("Page…"))
    .when(When::Pages),
    Command::run(
        "win.search",
        n_("Show the search results in the sidebar"),
        &["<Control><Alt>f"],
        Panes,
        Nothing,
    )
    .label(n_("Searc_h Results")),
    Command::run(
        "win.spelling",
        n_("Spelling and Grammar"),
        &["<Control>colon"],
        Panes,
        Nothing,
    )
    .label(n_("Spe_lling and Grammar"))
    .iwork(n_("Show Spelling and Grammar")),
    Command::run(
        "win.zoom('in')",
        n_("Zoom in"),
        &["<Control>plus", "<Control>equal"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.zoom('out')",
        n_("Zoom out"),
        &["<Control>minus"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.zoom('1')",
        n_("Actual size"),
        &["<Control>0"],
        Panes,
        Nothing,
    ),
    Command::run(
        "win.zoom-to-selection",
        n_("Zoom to the selection"),
        &["<Control>parenright"],
        Panes,
        Nothing,
    )
    .label(n_("Zoom to _Selection"))
    .when(When::Selection),
    Command::run("win.fullscreen", n_("Fullscreen"), &["F11"], Panes, Nothing)
        .label(n_("_Fullscreen"))
        .iwork(n_("Enter Full Screen")),
    // Text, and the editing of what is selected.
    Command::run("win.undo", n_("Undo"), &["<Control>z"], Text, Nothing),
    Command::run(
        "win.redo",
        n_("Redo"),
        &["<Control><Shift>z", "<Control>y"],
        Text,
        Nothing,
    ),
    Command::run("win.cut", n_("Cut"), &["<Control>x"], Text, Nothing)
        .label(n_("Cu_t"))
        .when(When::Selection),
    Command::run("win.copy", n_("Copy"), &["<Control>c"], Text, Nothing)
        .label(n_("_Copy"))
        .when(When::Selection),
    Command::run("win.paste", n_("Paste"), &["<Control>v"], Text, Nothing)
        .label(n_("_Paste"))
        .when(When::Clipboard),
    // Ctrl+Shift+V is Paste Special in GNOME.
    Command::run(
        "win.paste-match-style",
        n_("Paste and match style"),
        &["<Control><Shift>v", "<Control><Shift><Alt>v"],
        Text,
        Nothing,
    )
    .label(n_("Paste and _Match Style"))
    .when(When::Clipboard),
    // Its key in iWork is that of Paste and Match Style in GNOME.
    Command::menu("win.paste-formula-results", n_("Paste _Formula Results"))
        .when(When::CopiedFormulas),
    Command::menu("win.insert-copied-rows", n_("Insert Copied Rows")).when(When::CopiedCells),
    Command::menu("win.insert-copied-columns", n_("Insert Copied Columns")).when(When::CopiedCells),
    // Of iWork '09, to move cells to a place that is out of sight.
    Command::menu("win.mark-for-move", n_("Mark for Move")).when(When::OneRange),
    Command::menu("win.move-marked", n_("Move Marked Cells")).when(When::MarkedCells),
    Command::run(
        "win.select-all",
        n_("Select all"),
        &["<Control>a"],
        Text,
        Nothing,
    )
    .label(n_("Select _All")),
    Command::run(
        "win.deselect-all",
        n_("Deselect all"),
        &["<Control><Shift>a"],
        Text,
        Nothing,
    )
    .label(n_("_Deselect All")),
    Command::run(
        "win.special-characters",
        n_("Special characters"),
        &["<Control>period"],
        Text,
        Nothing,
    )
    .label(n_("Special _Characters…"))
    .iwork(n_("Emoji & Symbols")),
    Command::keys(n_("Line break"), &["<Shift>Return"], Text, Nothing),
    Command::keys(n_("Insert page break"), &["<Control>Return"], Text, Words),
    Command::keys(
        n_("Delete the word before"),
        &["<Control>BackSpace"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Move by word"),
        &["<Control>Left", "<Control>Right"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Move by paragraph"),
        &["<Control>Up", "<Control>Down"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Start or end of the line"),
        &["Home", "End"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Start or end of the document"),
        &["<Control>Home", "<Control>End"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Select while moving"),
        &["<Shift>Left", "<Shift>Right"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Change the level of a list item alone"),
        &["<Alt><Shift>Right", "<Alt><Shift>Left"],
        Text,
        Nothing,
    ),
    Command::run("win.bold", n_("Bold"), &["<Control>b"], Text, Nothing)
        .label(n_("_Bold"))
        .when(When::Letters),
    Command::run("win.italic", n_("Italic"), &["<Control>i"], Text, Nothing)
        .label(n_("_Italic"))
        .when(When::Letters),
    Command::run(
        "win.underline",
        n_("Underline"),
        &["<Control>u"],
        Text,
        Nothing,
    )
    .label(n_("_Underline"))
    .when(When::Letters),
    Command::run(
        "win.font-bigger",
        n_("Make the text bigger"),
        &["<Control>greater"],
        Text,
        Nothing,
    )
    .label(n_("Bi_gger"))
    .when(When::Letters),
    Command::run(
        "win.font-smaller",
        n_("Make the text smaller"),
        &["<Control>less"],
        Text,
        Nothing,
    )
    .label(n_("S_maller"))
    .when(When::Letters),
    Command::run(
        "win.tighten-spacing",
        n_("Tighten the character spacing"),
        &["<Control><Alt>bracketleft"],
        Text,
        Nothing,
    )
    .label(n_("_Tighten"))
    .when(When::Letters),
    Command::run(
        "win.loosen-spacing",
        n_("Loosen the character spacing"),
        &["<Control><Alt>bracketright"],
        Text,
        Nothing,
    )
    .label(n_("_Loosen"))
    .when(When::Letters),
    Command::run(
        "win.superscript",
        n_("Superscript"),
        &["<Control><Alt>plus", "<Control><Alt>equal"],
        Text,
        Nothing,
    )
    .label(n_("_Superscript"))
    .when(When::Letters),
    Command::run(
        "win.subscript",
        n_("Subscript"),
        &["<Control><Alt>minus"],
        Text,
        Nothing,
    )
    .label(n_("Su_bscript"))
    .when(When::Letters),
    Command::keys(
        n_("Decrease or increase the indent"),
        &["<Control>bracketleft", "<Control>bracketright"],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Type a nonbreaking space"),
        &["<Control><Shift>space"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.insert-link",
        n_("Add or edit a link"),
        &["<Control>k"],
        Text,
        Nothing,
    )
    .label(n_("_Hyperlink"))
    .iwork(n_("Add Link…"))
    .when(When::Link),
    Command::run(
        "win.align('left')",
        n_("Align left"),
        &["<Control>braceleft"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.align('center')",
        n_("Center"),
        &["<Control>bar"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.align('right')",
        n_("Align right"),
        &["<Control>braceright"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.align('justify')",
        n_("Justify"),
        &["<Control><Alt>bar"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.table-auto-align",
        n_("Align a cell automatically"),
        &["<Control><Alt>u"],
        Text,
        Nothing,
    )
    .iwork(n_("Auto-Align Table Cell"))
    .when(When::CellsLook),
    Command::run(
        "win.copy-style",
        n_("Copy style"),
        &["<Control><Alt>c"],
        Text,
        Nothing,
    )
    .label(n_("Cop_y Style"))
    .when(When::Look),
    Command::run(
        "win.paste-style",
        n_("Paste style"),
        &["<Control><Alt>v"],
        Text,
        Nothing,
    )
    .label(n_("Paste Sty_le"))
    .when(When::CopiedLook),
    Command::keys(
        n_("Apply the style of the key"),
        &[
            "<Control>1",
            "<Control>2",
            "<Control>3",
            "<Control>4",
            "<Control>5",
            "<Control>6",
            "<Control>7",
            "<Control>8",
        ],
        Text,
        Nothing,
    ),
    Command::keys(
        n_("Apply a style and drop the formatting over it"),
        &["<Control><Shift>1"],
        Text,
        Nothing,
    ),
    Command::run(
        "win.check-spelling",
        n_("Find the next misspelled word"),
        &["<Control>semicolon"],
        Text,
        Nothing,
    )
    .label(n_("_Check Document Now")),
    // Objects.
    // Desk alone has it: iWork reaches the first object with the pointer or
    // VoiceOver. The key is that of LibreOffice (SF-69 AC-6).
    Command::run(
        "win.next-object",
        n_("Select the next object"),
        &["<Shift>F4"],
        Objects,
        Nothing,
    ),
    Command::run(
        "win.duplicate-objects",
        n_("Duplicate"),
        &["<Control>d"],
        Objects,
        Nothing,
    )
    .label(n_("Dupl_icate"))
    .when(When::Object),
    // Delete, Replace Image… and Replace Movie… of the context menu of
    // objects, as mockups 66 draw it (B-248, B-124-media).
    Command::run("win.delete-objects", "", &[], Objects, Nothing)
        .label(n_("_Delete"))
        .when(When::Object),
    Command::run("win.replace-image", "", &[], Objects, Nothing)
        .label(n_("Replace _Image…"))
        .when(When::Image),
    Command::run("win.replace-movie", "", &[], Objects, Nothing)
        .label(n_("Replace Mo_vie…"))
        .when(When::Movie),
    Command::run("win.edit-equation", "", &[], Objects, Nothing)
        .label(n_("Edit E_quation…"))
        .when(When::EditEquation),
    // Shift-Cmd-D of iWork duplicates the document in Desk.
    Command::run("win.edit-chart-data", "", &[], Objects, Nothing)
        .label(n_("Edit Chart _Data"))
        .when(When::ChartTable),
    // Ctrl+Shift+V is Paste Special in GNOME, so Choose… of Pages moves to
    // Ctrl+Alt+P, for picture.
    Command::run(
        "win.insert-picture",
        n_("Choose an image, movie or sound"),
        &["<Control><Alt>p"],
        Objects,
        Nothing,
    )
    .label(n_("_Image, Movie or Sound…"))
    .iwork(n_("Choose…")),
    // Insert > Equation of Pages 15.4, Option-Command-E (W104).
    Command::run(
        "win.insert-equation",
        n_("Insert an equation"),
        &["<Control><Alt>e"],
        Objects,
        Nothing,
    )
    .label(n_("_Equation…"))
    .when(When::Equation),
    // Insert > Line > Draw with Pen of iWork 16.0, Option-Shift-Command-P.
    Command::run(
        "win.draw-with-pen",
        n_("Draw with the pen"),
        &["<Control><Shift><Alt>p"],
        Objects,
        Nothing,
    )
    .label(n_("Pe_n"))
    .iwork(n_("Draw with Pen")),
    // The mask of an image on the page; a shape selected with it becomes
    // the mask (OBJ-04, W108).
    Command::run(
        "win.edit-mask",
        n_("Change the mask of the image"),
        &["<Control><Shift>m"],
        Objects,
        Nothing,
    )
    .label(n_("_Edit Mask"))
    .iwork(n_("Mask with Selection"))
    .when(When::Mask),
    Command::run(
        "win.bring-to-front",
        n_("Bring to front"),
        &["<Control><Shift>bracketright"],
        Objects,
        Nothing,
    )
    .label(n_("Bring to _Front"))
    .when(When::Forward),
    Command::run(
        "win.bring-forward",
        n_("Bring forward"),
        &["<Control>bracketright"],
        Objects,
        Nothing,
    )
    .label(n_("Bring _Forward"))
    .when(When::Forward),
    Command::run(
        "win.send-backward",
        n_("Send backward"),
        &["<Control>bracketleft"],
        Objects,
        Nothing,
    )
    .label(n_("Send _Backward"))
    .when(When::Backward),
    Command::run(
        "win.send-to-back",
        n_("Send to back"),
        &["<Control><Shift>bracketleft"],
        Objects,
        Nothing,
    )
    .label(n_("Send to Bac_k"))
    .when(When::Backward),
    Command::run(
        "win.group",
        n_("Group"),
        &["<Control><Alt>g"],
        Objects,
        Nothing,
    )
    .label(n_("_Group"))
    .when(When::Objects),
    Command::run(
        "win.ungroup",
        n_("Ungroup"),
        &["<Control><Shift><Alt>g"],
        Objects,
        Nothing,
    )
    .label(n_("_Ungroup"))
    .when(When::Group),
    Command::run("win.lock", n_("Lock"), &["<Control>l"], Objects, Nothing)
        .label(n_("_Lock"))
        .when(When::Unlocked),
    Command::run(
        "win.unlock",
        n_("Unlock"),
        &["<Control><Shift><Alt>l"],
        Objects,
        Nothing,
    )
    .label(n_("U_nlock"))
    .when(When::Locked),
    // Format > Advanced of iWork, which Desk has as the Placeholder row of
    // the Arrange tab too. Each takes its own mark away when it is there.
    Command::run(
        "win.define-text-placeholder",
        n_("Define as text placeholder"),
        &["<Control><Shift><Alt>t"],
        Objects,
        Nothing,
    )
    .when(When::TextPlaceholder),
    Command::run(
        "win.define-media-placeholder",
        n_("Define as media placeholder"),
        &["<Control><Shift><Alt>i"],
        Objects,
        Nothing,
    )
    .when(When::MediaPlaceholder),
    Command::keys(
        n_("Nudge the selected objects"),
        &["Left", "Right", "Up", "Down"],
        Objects,
        Nothing,
    ),
    Command::keys(n_("Deselect the objects"), &["Escape"], Objects, Pages),
    // What the documents hold.
    Command::run(
        "win.ruler",
        n_("Show ruler"),
        &["<Control>r"],
        Container,
        Nothing,
    )
    .label(n_("_Ruler"))
    .iwork(n_("Show Rulers")),
    Command::run(
        "win.invisibles",
        n_("Show invisibles (breaks and spaces)"),
        &["<Control><Shift>i"],
        Container,
        Words,
    )
    .label(n_("_Invisibles")),
    Command::run(
        "win.show-layout",
        n_("Show layout"),
        &["<Control><Shift>l"],
        Container,
        Words,
    )
    .label(n_("_Layout")),
    Command::run(
        "win.screen-view",
        n_("Screen View"),
        &["<Control><Shift>r"],
        Container,
        Words,
    )
    .label(n_("Scr_een View"))
    .iwork(n_("Enter Screen View")),
    // ⇧⌘K, ⌥⌘K and ⇧⌥⌘K in Pages 15.4 (W149).
    Command::run(
        "win.insert-comment",
        n_("Comment on the selection or the word"),
        &["<Control><Shift>k"],
        Container,
        Nothing,
    )
    .label(n_("Co_mment"))
    .when(When::Anchor),
    Command::run(
        "win.next-comment",
        n_("Next comment"),
        &["<Control><Alt>k"],
        Container,
        Nothing,
    )
    .label(n_("Next Comment"))
    .iwork(n_("Show Next Comment or Change"))
    .when(When::Comments),
    Command::run(
        "win.previous-comment",
        n_("Previous comment"),
        &["<Control><Shift><Alt>k"],
        Container,
        Nothing,
    )
    .label(n_("Previous Comment"))
    .iwork(n_("Show Previous Comment or Change"))
    .when(When::Comments),
    // The shortcuts approved on 14/11/2026: Ctrl+M for a new slide,
    // Ctrl+Shift+H to skip it and F5 to play (KGNM-11).
    Command::run(
        "win.new-slide",
        n_("New slide"),
        &["<Control>m"],
        Container,
        Slides,
    )
    .label(n_("_New Slide")),
    Command::run(
        "win.skip-slide",
        n_("Skip slide"),
        &["<Control><Shift>h"],
        Container,
        Slides,
    )
    .label(n_("_Skip Slide")),
    Command::run(
        "win.comment-slide",
        n_("Comment on the slide"),
        &[],
        Container,
        Slides,
    )
    .label(n_("_Add Comment")),
    Command::run(
        "win.presenter-notes",
        n_("Presenter Notes"),
        &["<Control><Shift>p"],
        Container,
        Slides,
    )
    .label(n_("Presenter _Notes"))
    .iwork(n_("Show Presenter Notes")),
    Command::keys(
        n_("Previous or next slide"),
        &["Page_Up", "Page_Down"],
        Container,
        Slides,
    ),
    Command::keys(
        n_("First or last slide"),
        &["Home", "End"],
        Container,
        Slides,
    ),
    Command::run(
        "win.play",
        n_("Play the presentation"),
        &["F5"],
        Container,
        Slides,
    )
    .label(n_("Play from _Start")),
    // The commands of the menus with no key, in the order of the menus.
    Command::menu("win.versions", n_("_Browse Versions…")).iwork(n_("Browse All Versions…")),
    Command::menu("win.export-pdf", n_("_PDF…")),
    Command::menu("win.export-word", n_("_Word…")).needs(Words),
    Command::menu("win.export-epub", n_("_EPUB…")).needs(Words),
    Command::menu("win.lock-document", n_("_Lock Document")),
    Command::menu("win.language-region", n_("_Language and Region…"))
        .iwork(n_("Language & Region…")),
    Command::menu("win.reduce-file-size", n_("Reduce File _Size…")),
    Command::menu("win.save-copy", n_("Save a _Copy…")),
    Command::menu("win.rename", n_("Re_name…")),
    Command::menu("win.move-to", n_("_Move To…")),
    Command::menu("win.revert", n_("Revert to _Last Opened")),
    Command::menu("win.import-styles", n_("_Import Styles…")),
    Command::menu("win.thumbnails", n_("Page _Thumbnails")).needs(Pages),
    Command::menu("win.contents", n_("Table of C_ontents")).needs(Pages),
    // Ctrl+Shift+T, the key of Pages, shows the styles (D-284).
    Command::menu("win.comments", n_("_Comments"))
        .iwork(n_("Show Comments Pane"))
        .keyed(&["<Control><Shift><Alt>c"], Panes),
    Command::menu("win.edit-page-templates", n_("Edit Page _Templates"))
        .needs(Pages)
        .keyed(&["<Control><Shift>e"], Container),
    // View ▸ Guides, as in iWork 16.0 (OBJ-28).
    Command::menu("win.show-guides", n_("Show _Guides")),
    Command::menu("win.show-template-guides", n_("Show Page _Template Guides")).needs(Words),
    Command::menu("win.clear-guides", n_("_Clear All Guides")).when(When::Guides),
    Command::menu("win.copy-guides", n_("C_opy Guides"))
        .when(When::Guides)
        .needs(Slides),
    Command::menu("win.paste-guides", n_("_Paste Guides"))
        .when(When::CopiedGuides)
        .needs(Slides),
    Command::menu("win.warnings", n_("Document _Warnings")).iwork(n_("Show Warnings")),
    Command::menu("win.outline", n_("As _Outline")).needs(Pages),
    Command::menu("win.text-size('auto')", n_("_Auto")).needs(Pages),
    Command::menu("win.text-size('bigger')", n_("_Bigger")).needs(Pages),
    Command::menu("win.text-size('smaller')", n_("_Smaller")).needs(Pages),
    Command::menu("win.insert-table", n_("_Table")),
    // A click on the Table button with Option, in iWork '09.
    Command::menu("win.draw-table", n_("Draw a Table")),
    Command::menu("win.insert-table-kind('headers')", n_("Table With Headers")),
    Command::menu("win.insert-table-kind('basic')", n_("Basic Table")),
    Command::menu("win.insert-table-kind('plain')", n_("Plain Table")),
    Command::menu("win.insert-table-kind('sums')", n_("Table With Sums")),
    Command::menu("win.insert-text-box", n_("Te_xt Box")),
    Command::menu("win.insert-model", n_("3D _Object…")),
    Command::menu("win.record-audio", n_("Record _Audio…")).when(When::NoTemplates),
    Command::menu("win.insert-image-gallery", n_("Image _Gallery")).when(When::NoTemplates),
    Command::menu("win.insert-drawing", n_("Dra_wing")),
    // Add Page works whatever is selected, where Page Break is of the
    // text (PS-1714, PS-2462).
    Command::menu("win.add-page", n_("_Blank Page"))
        .named(n_("Add Page"))
        .needs(Words),
    Command::menu("win.insert-page-break", n_("_Page Break"))
        .named(n_("Insert page break"))
        .when(When::InText)
        .needs(Pages),
    Command::menu("win.insert-column-break", n_("_Column Break"))
        .named(n_("Insert column break"))
        .when(When::OnPage),
    Command::menu("win.insert-layout-break", n_("_Layout Break"))
        .named(n_("Insert layout break"))
        .needs(Pages),
    Command::menu("win.insert-section-break", n_("_Section Break"))
        .named(n_("Insert section break"))
        .when(When::Break)
        .needs(Pages),
    Command::menu("win.captured-pages", n_("_Captured Pages…")).needs(Pages),
    Command::menu("win.insert-auto-page-numbers", n_("_Auto Page Numbers…")).needs(Pages),
    Command::menu("win.insert-page-number", n_("Page _Number")).when(When::AtCursor),
    Command::menu("win.insert-page-count", n_("Page Co_unt")).when(When::AtCursor),
    Command::menu("win.insert-date", n_("_Date"))
        .iwork(n_("Date & Time"))
        .when(When::InText),
    Command::menu("win.insert-file-name", n_("_File Name")).when(When::InText),
    Command::menu("win.insert-note", n_("Foot_note"))
        .when(When::InText)
        .needs(Pages),
    Command::menu("win.next-note", n_("Ne_xt Note")).needs(Pages),
    Command::menu("win.previous-note", n_("Pre_vious Note")).needs(Pages),
    Command::menu("win.update-toc", n_("Update Table of C_ontents")).needs(Pages),
    Command::menu("win.insert-bookmark", n_("_Bookmark"))
        .when(When::InText)
        .needs(Pages)
        .keyed(&["<Control><Alt>b"], Text),
    Command::menu(
        "win.inspector-tab::bookmarks",
        n_("Manage Bookmark _Suggestions"),
    ),
    Command::menu("win.edit-link", n_("Edit _Link…")).when(When::OnLink),
    Command::menu("win.remove-link", n_("_Remove Link")).when(When::OnLink),
    Command::menu("win.add-linked-text-box", n_("Add _Linked Text Box")).needs(Words),
    Command::menu("win.start-thread", n_("Start _Thread"))
        .when(When::Unlinked)
        .needs(Words),
    Command::menu("win.new-thread", n_("_New Thread"))
        .iwork(n_("Create New Thread"))
        .when(When::Thread)
        .needs(Words),
    Command::menu("win.thread-place", n_("_Layout Order"))
        .when(When::Thread)
        .needs(Words),
    Command::menu(
        "win.select-thread",
        n_("_Select All Text Boxes in the Thread"),
    )
    .when(When::Linked)
    .needs(Words),
    Command::menu("win.remove-from-thread", n_("_Remove from the Thread"))
        .when(When::Thread)
        .needs(Words),
    Command::menu("win.insert-connection", n_("S_traight Connection Line")),
    Command::menu(
        "win.insert-curved-connection",
        n_("C_urved Connection Line"),
    ),
    Command::menu(
        "win.insert-corner-connection",
        n_("Corn_er Connection Line"),
    )
    .iwork(n_("Right Angle Connection Line")),
    Command::menu("win.change-line-type", n_("Change Line Type")).when(When::Connection),
    Command::menu("win.save-as-template", n_("Save as _Template…")),
    Command::menu("win.convert-to-page-layout", n_("Convert to Page _Layout…")).needs(Words),
    Command::menu(
        "win.convert-to-word-processing",
        n_("Convert to _Word Processing"),
    )
    .needs(Words),
    Command::menu("win.find-in-menu", n_("_Find…")),
    Command::menu("win.play-from-slide", n_("Play from _This Slide")),
    Command::menu("win.rehearse", n_("_Rehearse Slideshow")),
    Command::menu("win.record", n_("Re_cord Slideshow…")),
    Command::menu("win.presenter-display", n_("_Presenter Display")),
    Command::menu("win.play-in-window", n_("Play in a _Window")),
    Command::menu("win.slide-outline", n_("_Outline")),
    Command::menu("win.masters", n_("_Master Slides")),
    Command::menu("win.light-table", n_("Light _Table")),
    Command::menu("win.insert-chart", n_("C_hart")),
    // A click on the Charts button with Option, in iWork '09.
    Command::menu("win.draw-chart", n_("Draw a Chart")),
    Command::menu("win.duplicate-slide", n_("_Duplicate Slide")),
    Command::menu("win.delete-slide", n_("_Delete Slide")),
    Command::menu(
        "win.distribute-objects('horizontally')",
        n_("_Horizontally"),
    )
    .when(When::Spread),
    Command::menu("win.distribute-objects('vertically')", n_("_Vertically")).when(When::Spread),
    Command::menu("win.distribute-objects('evenly')", n_("_Evenly")).when(When::Spread),
    Command::menu("win.flip-horizontal", n_("Flip _Horizontally")).when(When::Flip),
    Command::menu("win.flip-vertical", n_("Flip _Vertically")).when(When::Flip),
    Command::menu("win.make-editable", n_("Make _Editable")).when(When::OnlyShapes),
    Command::menu("win.make-sharp-point", n_("Make Sharp Point")).when(When::Points),
    Command::menu("win.make-smooth-point", n_("Make Smooth Point")).when(When::Points),
    Command::menu("win.make-bezier-point", n_("Make Bézier Point")).when(When::Points),
    Command::menu("win.delete-points", n_("Delete")).when(When::Points),
    Command::menu("win.join-points", n_("Join")).when(When::Join),
    Command::menu("win.split-path", n_("Divide Path")).when(When::Split),
    Command::menu("win.close-path", n_("Close Path")).when(When::Close),
    Command::menu("win.smooth-path", n_("Smoo_th Path")).when(When::Shape),
    Command::menu("win.sharpen-path", n_("Sha_rpen Path")).when(When::Shape),
    Command::menu(
        "win.reset-text-handles",
        n_("_Reset Text and Object Handles"),
    )
    .when(When::OnlyShapes),
    Command::menu("win.unmask", n_("Reset _Mask")).when(When::Masked),
    // Format > Table of Pages 16.0, which the Table pane runs today.
    // Option and an arrow add a row or a column in Pages, Numbers and
    // Keynote 16.0 (NS-0112 to NS-0115). A table is an object in the
    // three apps, so the shortcuts list them with the objects.
    Command::run(
        "win.table-add-row-above",
        n_("Add row above"),
        &["<Alt>Up"],
        Objects,
        Nothing,
    )
    .label(n_("Add Row _Above"))
    .when(When::RowsAbove),
    Command::run(
        "win.table-add-row-below",
        n_("Add row below"),
        &["<Alt>Down"],
        Objects,
        Nothing,
    )
    .label(n_("Add Row _Below"))
    .when(When::RowsBelow),
    // Option-Cmd-Delete in iWork 16.0. Ctrl+Alt+Delete logs out of GNOME.
    Command::run(
        "win.table-delete-row",
        n_("Delete the rows"),
        &["<Alt>Delete"],
        Objects,
        Nothing,
    )
    .label(n_("_Delete Row"))
    .when(When::Rows),
    Command::run(
        "win.table-add-column-before",
        n_("Add column before"),
        &["<Alt>Left"],
        Objects,
        Nothing,
    )
    .label(n_("Add Column B_efore"))
    .when(When::MoreColumns),
    Command::run(
        "win.table-add-column-after",
        n_("Add column after"),
        &["<Alt>Right"],
        Objects,
        Nothing,
    )
    .label(n_("Add Column A_fter"))
    .when(When::MoreColumns),
    Command::run(
        "win.table-delete-column",
        n_("Delete the columns"),
        &["<Shift><Alt>Delete"],
        Objects,
        Nothing,
    )
    .label(n_("Delete Colum_n"))
    .when(When::Columns),
    Command::menu("win.table-fit-row", n_("Fit _Height to Content"))
        .iwork(n_("Resize Row to Fit Content"))
        .when(When::Filled),
    Command::menu("win.table-fit-column", n_("Fit _Width to Content"))
        .iwork(n_("Resize Column to Fit Content"))
        .when(When::Filled),
    Command::menu("win.table-distribute-rows", n_("Distribute _Rows Evenly")).when(When::ManyRows),
    Command::menu(
        "win.table-distribute-columns",
        n_("Distribute Colum_ns Evenly"),
    )
    .when(When::ManyColumns),
    Command::menu("win.table-wrap", n_("W_rap Text")).when(When::CellsLook),
    Command::menu(
        "win.conditional-highlighting",
        n_("Conditional _Highlighting…"),
    )
    .when(When::Table),
    Command::menu("win.table-reverse", n_("Reverse Table _Direction")).when(When::Table),
    // Only Pages '09 has the two (W129).
    Command::menu("win.text-to-table", n_("Convert Te_xt to Table"))
        .needs(Words)
        .when(When::BodyText),
    Command::menu("win.table-to-text", n_("Convert Table to Te_xt"))
        .needs(Words)
        .when(When::TableToText),
    // Ctrl-Option-Cmd and an arrow in iWork 16.0. Ctrl+Shift+Alt and an arrow
    // move the window to another workspace in GNOME.
    Command::run(
        "win.table-border('top')",
        n_("Add or Remove Top Border"),
        &["<Alt><Shift>Up"],
        Objects,
        Nothing,
    )
    .label(n_("Add or Remove Top Border"))
    .when(When::CellsLook),
    Command::run(
        "win.table-border('bottom')",
        n_("Add or Remove Bottom Border"),
        &["<Alt><Shift>Down"],
        Objects,
        Nothing,
    )
    .label(n_("Add or Remove Bottom Border"))
    .when(When::CellsLook),
    Command::run(
        "win.table-border('left')",
        n_("Add or Remove Left Border"),
        &["<Alt><Shift>Left"],
        Objects,
        Nothing,
    )
    .label(n_("Add or Remove Left Border"))
    .when(When::CellsLook),
    Command::run(
        "win.table-border('right')",
        n_("Add or Remove Right Border"),
        &["<Alt><Shift>Right"],
        Objects,
        Nothing,
    )
    .label(n_("Add or Remove Right Border"))
    .when(When::CellsLook),
    // Table > Select of iWork 16.0. The arrows are those of the spreadsheets
    // of GNOME, and Ctrl+Alt with them changes the workspace.
    Command::run(
        "win.table-select('row')",
        n_("Select the rows"),
        &["<Control><Alt>Return"],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('column')",
        n_("Select the columns"),
        &["<Control><Shift><Alt>Return"],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('first-in-row')",
        n_("Go to the first value in the row"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('last-in-row')",
        n_("Go to the last value in the row"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('first-in-column')",
        n_("Go to the first value in the column"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('last-in-column')",
        n_("Go to the last value in the column"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('to-first-in-row')",
        n_("Extend to the first value in the row"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('to-last-in-row')",
        n_("Extend to the last value in the row"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('to-first-in-column')",
        n_("Extend to the first value in the column"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::run(
        "win.table-select('to-last-in-column')",
        n_("Extend to the last value in the column"),
        &[],
        Objects,
        Nothing,
    )
    .when(When::Cells),
    Command::keys(n_("Edit the cell"), &["F2"], Objects, Nothing),
    Command::keys(
        n_("Go to the first or the last value in the row or the column"),
        &[
            "<Control>Left",
            "<Control>Right",
            "<Control>Up",
            "<Control>Down",
        ],
        Objects,
        Nothing,
    ),
    Command::keys(
        n_("Extend to the first or the last value in the row or the column"),
        &[
            "<Control><Shift>Left",
            "<Control><Shift>Right",
            "<Control><Shift>Up",
            "<Control><Shift>Down",
        ],
        Objects,
        Nothing,
    ),
    Command::run(
        "win.table-insert-date",
        n_("Insert the date in the cell"),
        &["<Control><Shift><Alt>d"],
        Objects,
        Nothing,
    )
    .iwork(n_("Insert Current Date"))
    .when(When::CellsLook),
    // T is Define as Text Placeholder.
    Command::run(
        "win.table-insert-time",
        n_("Insert the time in the cell"),
        &["<Control><Shift><Alt>h"],
        Objects,
        Nothing,
    )
    .iwork(n_("Insert Current Time"))
    .when(When::CellsLook),
    Command::menu("win.table-clear-cells", n_("C_lear"))
        .iwork(n_("Clear All"))
        .when(When::Cells),
    Command::menu("win.table-sort-ascending", n_("Sort _Ascending")).when(When::Sorts),
    Command::menu("win.table-sort-descending", n_("Sort _Descending")).when(When::Sorts),
    Command::run(
        "win.table-merge-cells",
        n_("Merge the cells"),
        &["<Control><Alt>m"],
        Objects,
        Nothing,
    )
    .label(n_("_Merge Cells"))
    .when(When::Merge),
    Command::run(
        "win.table-unmerge-cells",
        n_("Unmerge the cells"),
        &["<Control><Shift><Alt>m"],
        Objects,
        Nothing,
    )
    .iwork(n_("Unmerge Cells"))
    .when(When::Unmerge),
    Command::menu("win.quick-formula('SUM')", n_("_Sum")).when(When::OneRange),
    Command::menu("win.quick-formula('AVERAGE')", n_("_Average")).when(When::OneRange),
    Command::menu("win.quick-formula('MIN')", n_("_Minimum")).when(When::OneRange),
    Command::menu("win.quick-formula('MAX')", n_("Ma_ximum")).when(When::OneRange),
    Command::menu("win.quick-formula('COUNT')", n_("_Count")).when(When::OneRange),
    Command::menu("win.quick-formula('PRODUCT')", n_("_Product")).when(When::OneRange),
    Command::menu("win.new-formula", n_("_New Formula")).when(When::OneCell),
    Command::menu("win.formula-message", n_("Show Formula Message")).when(When::FormulaMessage),
    Command::menu("win.table-split-rows", n_("Split into Rows")).when(When::SplitRows),
    Command::menu("win.table-split-columns", n_("Split into Columns")).when(When::SplitColumns),
    Command::run(
        "win.table-autofill",
        n_("Autofill with the arrows"),
        &["<Control>backslash"],
        Objects,
        Nothing,
    )
    .label(n_("Autofill _With the Arrows"))
    .when(When::Autofill),
    Command::menu("win.table-fill-right", n_("Autofill _Right")).when(When::FillRight),
    Command::menu("win.table-fill-left", n_("Autofill _Left")).when(When::FillLeft),
    Command::menu("win.table-fill-down", n_("Autofill _Down")).when(When::FillDown),
    Command::menu("win.table-fill-up", n_("Autofill _Up")).when(When::FillUp),
    Command::run(
        "win.table-fill-from-above",
        n_("Fill the cells from the row above"),
        &["<Alt>backslash"],
        Objects,
        Nothing,
    )
    .label(n_("Autofill from Row _Above"))
    .when(When::FillAbove),
    Command::run(
        "win.table-fill-from-before",
        n_("Fill the cells from the column before"),
        &["<Control><Alt>backslash"],
        Objects,
        Nothing,
    )
    .label(n_("Autofill from Column _Before"))
    .when(When::FillBefore),
    Command::menu("win.break-apart", n_("Break Apart")).when(When::Compound),
    Command::menu("win.save-to-my-shapes", n_("Save to My Shapes…")).when(When::OnlyShapes),
    Command::menu("win.move-to-master", n_("Move Object to Section _Layout"))
        .needs(Words)
        .when(When::Object),
    Command::menu("win.move-to-page", n_("Move to _Page")).needs(Words),
    Command::menu(
        "win.background-selectable",
        n_("Make Background Objects _Selectable"),
    )
    .needs(Words),
    Command::menu(
        "win.masters-selectable",
        n_("Make Layout _Objects Selectable"),
    )
    .needs(Words),
    // Desk Writer gives Highlight its key.
    Command::menu("win.insert-highlight", n_("_Highlight")).when(When::Text),
    Command::menu("win.remove-comments", n_("_Remove Highlights and Comments")).when(When::Text),
    // Hide Comments of iWork, the same command with its state.
    Command::menu("win.show-comments", n_("_Show Comments")),
    Command::menu("win.delete-page", n_("Delete _Page…")).needs(Pages),
    Command::menu("win.none", n_("No Guesses Found")),
    Command::menu("win.field-date-update", n_("_Automatically Update on Open")),
    Command::menu("win.field-file-path", n_("Show _Directory Path")),
    Command::menu(
        "win.field-file-extension",
        n_("Always Show File_name Extension"),
    ),
    Command::menu("win.field-merge-sender", n_("Use as _Sender Field")),
    Command::menu("win.field-merge-own-card", n_("Fill With _My Card")),
    Command::menu("win.field-merge-single-line", n_("Single _Line Address")),
    Command::menu("win.fonts", n_("_Fonts…")).when(When::Letters),
    Command::menu("win.phonetic-guide", n_("P_honetic Guide…")).when(When::Text),
    Command::menu("win.remove-phonetic-guide", n_("_Remove Phonetic Guide")).when(When::Phonetic),
    Command::menu("win.track-changes", n_("_Track Changes")).needs(Pages),
    Command::menu("win.accept-change", n_("Acc_ept Change"))
        .when(When::Change)
        .needs(Pages)
        .keyed(&["<Control><Alt>a"], Container),
    Command::menu("win.reject-change", n_("Re_ject Change"))
        .when(When::Change)
        .needs(Pages)
        .keyed(&["<Control><Alt>r"], Container),
    Command::menu("win.accept-all-changes", n_("_Accept All Changes")).needs(Pages),
    Command::menu("win.reject-all-changes", n_("_Reject All Changes")).needs(Pages),
    Command::menu("win.save-final", n_("_Save a Copy as Final…")).needs(Words),
    Command::menu("win.convert-quotes", n_("Convert _Quotes")),
    Command::menu("win.make-upper-case", n_("Make _Upper Case")).when(When::Text),
    Command::menu("win.make-lower-case", n_("Make _Lower Case")).when(When::Text),
    Command::menu("win.capitalize", n_("_Capitalize")).when(When::Text),
    // It needs text across the lines of vertical text, B-100 (X1).
    Command::menu("win.rotate-to-horizontal", n_("_Rotate to Horizontal")),
    Command::menu("win.full-width", n_("Make Characters _Full Width")).when(When::Widens),
    Command::menu("win.half-width", n_("Make Characters _Half Width")).when(When::Narrows),
    Command::menu("win.no-spacing", n_("Use _None"))
        .named(n_("No character spacing"))
        .when(When::Letters),
    Command::menu("win.default-baseline", n_("Use _Default"))
        .named(n_("Default baseline"))
        .when(When::Letters),
    Command::menu("win.raise-baseline", n_("_Raise"))
        .named(n_("Raise the text"))
        .when(When::Letters),
    Command::menu("win.lower-baseline", n_("_Lower"))
        .named(n_("Lower the text"))
        .when(When::Letters),
    Command::menu(
        "win.check-spelling-while-typing",
        n_("Check Spelling While _Typing"),
    ),
    Command::menu(
        "win.proofread-while-typing",
        n_("Check _Grammar While Typing"),
    ),
    Command::menu(
        "win.look-up-dictionary",
        n_("Look Up in _Dictionary and Thesaurus"),
    ),
    Command::menu("win.look-up-web", n_("Search the _Web")),
    Command::menu("win.look-up-wikipedia", n_("Search in Wi_kipedia")),
    Command::menu("win.statistics", n_("Show _Statistics")).needs(Words),
    Command::menu("win.strikethrough", n_("_Strikethrough")).when(When::Letters),
    Command::menu("win.text-direction", n_("_Right to Left")).when(When::Letters),
    Command::menu("win.reverse-columns", n_("Re_verse Column Order")).when(When::InColumns),
    Command::menu("win.decrease-indent", n_("_Decrease Indent"))
        .iwork(n_("Decrease Indent Level"))
        .when(When::Indented),
    Command::menu("win.increase-indent", n_("_Increase Indent"))
        .iwork(n_("Increase Indent Level"))
        .when(When::Paragraphs),
    Command::menu("win.instant-alpha", n_("_Instant Alpha")).when(When::Image),
    Command::menu("win.restore-colors", n_("Restore _Colors")).when(When::Cleared),
    Command::menu("win.reapply-defaults", n_("Reapply _Defaults to Selection")),
    Command::menu(
        "win.default-text-box",
        n_("Set as Default _Text Box Appearance"),
    )
    .when(When::TextBox),
    Command::menu("win.connection-lines", n_("Show Co_nnection Lines")),
    Command::menu("win.go-to-slide('first')", n_("_First Slide")),
    Command::menu("win.go-to-slide('last')", n_("_Last Slide")),
    Command::menu("win.go-to-page-end('first')", n_("_First Page"))
        .when(When::Pages)
        .needs(Pages),
    Command::menu("win.go-to-page-end('last')", n_("_Last Page"))
        .when(When::Pages)
        .needs(Pages),
    Command::menu("win.zoom('content')", n_("Zoom to Fit _Content")),
    Command::menu("win.auto-center", n_("_Auto-Center")),
    Command::menu(
        "win.update-object-style",
        n_("_Update Style from Selection"),
    ),
    Command::menu("win.new-object-style", n_("_New Style from Selection")).when(When::One),
    Command::menu("win.default-object-style", n_("Define as _Default Style")),
    Command::menu("win.rename-object-style", n_("_Rename Style…")),
    Command::menu("win.delete-object-style", n_("De_lete Style")),
    Command::menu("win.copy-table-style", n_("Copy Table Style")).when(When::Table),
    Command::menu("win.paste-table-style", n_("Paste Table Style")).when(When::Table),
    Command::menu("win.create-table-style", n_("Create Table Style")).when(When::Table),
    Command::menu(
        "win.reapply-table-style",
        n_("Reapply Table Style to Selection"),
    )
    .when(When::Table),
    Command::menu(
        "win.clear-table-style",
        n_("Clear _Overrides and Apply Style"),
    )
    .when(When::Table),
    Command::menu(
        "win.redefine-table-style",
        n_("Re_define Style from Selection"),
    )
    .when(When::Table),
    Command::menu(
        "win.table-style-from-image",
        n_("Create Style from _Image…"),
    )
    .when(When::Table),
    Command::menu("win.rename-table-style", n_("_Rename Style…")).when(When::Table),
    Command::menu("win.delete-table-style", n_("De_lete Style")).when(When::Table),
    Command::menu("win.apply-chart-style", n_("_Apply Chart Style")).when(When::ChartData),
    Command::menu(
        "win.redefine-chart-style",
        n_("Re_define Style from Selection"),
    )
    .when(When::ChartData),
    Command::menu("win.create-chart-style", n_("Create Chart Style…")).when(When::ChartData),
    Command::menu(
        "win.chart-style-from-image",
        n_("Create Style from _Image…"),
    )
    .when(When::ChartData),
    Command::menu("win.delete-chart-style", n_("De_lete Style")).when(When::ChartData),
    Command::menu("win.copy-as-pdf", n_("Copy as PD_F")).when(When::Chart),
    Command::menu("win.chart-type", n_("Chart Type")).when(When::Charts),
    // Hide Title and so on, for a chart that shows it.
    Command::menu("win.chart-title", n_("Show _Title")).when(When::ChartData),
    Command::menu("win.chart-legend", n_("Show Le_gend")).when(When::ChartData),
    Command::menu("win.chart-border", n_("Show _Border")).when(When::ChartData),
    Command::menu("win.chart-y-name", n_("Show Y Axis Name")).when(When::ChartData),
    Command::menu("win.chart-y-labels", n_("Show Y Axis Labels")).when(When::ChartData),
    Command::menu("win.chart-y2-name", n_("Show Y2 Axis Name")).when(When::ChartData),
    Command::menu("win.chart-y2-labels", n_("Show Y2 Axis Labels"))
        .iwork(n_("Show Y2 Axis Title"))
        .when(When::ChartData),
    Command::menu("win.chart-x-name", n_("Show X Axis Name"))
        .iwork(n_("Show X Axis Title"))
        .when(When::ChartData),
    Command::menu("win.chart-x-labels", n_("Show X Axis Labels")).when(When::ChartData),
    Command::menu("win.chart-series-names", n_("Show Series Names")).when(When::ChartData),
    Command::menu("win.chart-value-labels", n_("Show Series Value Labels")).when(When::ChartData),
    Command::menu(
        "styles.new-paragraph",
        n_("New _Paragraph Style from Selection…"),
    ),
    Command::menu(
        "styles.new-character",
        n_("New _Character Style from Selection…"),
    ),
    Command::menu("styles.new-list", n_("New _List Style from Selection…")),
    Command::menu("styles.in-use", n_("Show Only Styles in _Use")),
    Command::menu("styles.redefine", n_("Re_define from Selection")),
    Command::menu("styles.revert", n_("Clear O_verride")),
    Command::menu("styles.select-uses", n_("_Select All Uses")),
    Command::menu("styles.replace-uses", n_("Re_place All Uses…")),
    Command::menu("styles.next-style", n_("_Following Paragraph Style…")),
    Command::menu("styles.rename", n_("_Rename Style…")),
    Command::menu("styles.delete", n_("_Delete Style…")),
    Command::menu("thumbs.cut", n_("Cu_t")),
    Command::menu("thumbs.copy", n_("_Copy")),
    Command::menu("thumbs.paste", n_("_Paste")),
    Command::menu("thumbs.duplicate", n_("D_uplicate")),
    Command::menu("thumbs.delete", n_("_Delete")),
    Command::menu("thumbs.select-all", n_("Select _All")),
    Command::menu("win.page-layout('one')", n_("_One Page")).needs(Pages),
    Command::menu("win.page-layout('two')", n_("_Two Pages")).needs(Pages),
    Command::menu("win.combine-shapes('unite')", n_("Unite Shapes")).when(When::Shapes),
    Command::menu("win.combine-shapes('intersect')", n_("Intersect Shapes")).when(When::Shapes),
    Command::menu("win.combine-shapes('subtract')", n_("Subtract Shapes")).when(When::Shapes),
    Command::menu("win.combine-shapes('exclude')", n_("Exclude Shapes")).when(When::Shapes),
    Command::menu("win.ignore-spelling", n_("_Ignore Spelling")),
    Command::menu("win.learn-spelling", n_("_Learn Spelling")),
    Command::menu("win.never-hyphenate", n_("Never _Hyphenate")),
    Command::menu("win.allow-hyphenation", n_("Allow _Hyphenation")),
    Command::menu("win.set-password", n_("Set Pass_word…")),
    Command::menu("win.change-password", n_("Change Pass_word…")),
    Command::menu("win.page-templates", n_("Page _Templates…")).needs(Pages),
    Command::menu("win.reapply-page-template", n_("_Reapply Page Template"))
        .when(When::Template)
        .needs(Pages),
    Command::menu("win.mail-merge", n_("_Mail Merge…"))
        .when(When::MergeFields)
        .needs(Pages),
    Command::menu("win.new-character-style", n_("_New Style from Selection"))
        .when(When::TextOverrides),
    Command::menu("app.about", n_("_About {app}")),
    // The commands of an action with a parameter: the items of the menus
    // are its values, under its label, or named by what they go to.
    Command::menu("win.zoom", n_("_Zoom")),
    Command::menu("win.align", n_("_Alignment")).when(When::Paragraphs),
    Command::menu("win.align-objects", n_("_Align Objects")).when(When::Object),
    Command::menu("win.mask-with-shape", n_("Mask with S_hape")).when(When::Image),
    Command::menu("win.author-color", n_("_Author Color")),
    Command::menu("win.markup", n_("Change _Markup")).needs(Pages),
    Command::menu("win.insert-chart-kind", n_("C_hart")),
    Command::menu("win.insert-shape", n_("S_hape")),
    Command::menu("win.insert-toc-in", n_("_Table of Contents"))
        .when(When::InText)
        .needs(Pages),
    Command::menu("win.navigate", n_("Previous or Next Place"))
        .when(When::Step)
        .needs(Pages),
    Command::menu("win.navigate-by", n_("Navigate _By")).needs(Pages),
    Command::menu("win.count", n_("Word Count")).needs(Pages),
    Command::menu("win.object-wrap", n_("_Wrap")).needs(Words),
    Command::menu("win.paragraph-style", n_("Paragraph Style")).when(When::Letters),
    Command::menu("win.character-style", n_("C_haracter Style")).when(When::Letters),
    Command::menu("win.list-style", n_("L_ist")).when(When::Lists),
    Command::menu("win.line-spacing", n_("_Line Spacing")).when(When::Letters),
    Command::menu("win.columns", n_("Col_umns")).when(When::Lists),
    Command::menu("win.correct-spelling", n_("Guesses")),
    Command::menu("win.field-number-format", n_("Number _Format")),
    Command::menu("win.field-date-format", n_("Date and Time _Format")),
    Command::menu("win.field-merge-name", n_("Change _Field")),
    Command::menu("win.insert-sender-field", n_("_Sender Field")).when(When::InText),
    Command::menu("win.insert-merge-field", n_("_Mail Merge Field")).when(When::InText),
    Command::menu("merge.source", n_("Populate With")),
    Command::menu("styles.shortcut", n_("_Shortcut")),
];

/// The commands on Shift and a symbol, by the symbol the keyboard sends
/// then: Ctrl+Shift+] comes as Ctrl+}, which aligns text to the right. The
/// window runs them while an object is selected, before the keys of the
/// text (OBJ-24, L-009).
pub(crate) const SHIFTED: [(gtk::gdk::Key, &str); 2] = [
    (gtk::gdk::Key::braceleft, "win.send-to-back"),
    (gtk::gdk::Key::braceright, "win.bring-to-front"),
];

impl Profile {
    /// Whether the app has what `needs` names.
    pub(crate) fn has(&self, needs: Needs) -> bool {
        match needs {
            Nothing => true,
            Files => self.files.is_some(),
            NoFiles => self.files.is_none(),
            Pages => self.container != ContainerKind::Sheets,
            Words => self.container == ContainerKind::Pages,
            Guide => self.guide,
            Slides => self.container == ContainerKind::Slides,
        }
    }

    /// Whether the keys of a command that needs `needs` are set in the
    /// app. The actions of the pages are in every window, an app with an
    /// area of its own included, so their keys stay set there as they
    /// were; the dialog alone leaves them out.
    pub(crate) fn binds(&self, needs: Needs) -> bool {
        needs == Pages || self.has(needs)
    }

    /// The names of the actions of the window that only a document of pages
    /// or of slides has, when the app has neither (B-170 AC-29).
    pub(crate) fn missing(&self) -> std::collections::HashSet<String> {
        let mut out = std::collections::HashSet::new();
        if self.has(Pages) {
            return out;
        }
        for command in self.register() {
            if matches!(command.needs, Pages | Words)
                && let Some((action, _)) = command
                    .action
                    .and_then(|a| gio::Action::parse_detailed_name(a).ok())
                && let Some(name) = action.strip_prefix("win.")
            {
                out.insert(name.to_owned());
            }
        }
        out
    }

    /// Every command of the register in the app: the shared ones, then its
    /// own. A command of its own takes over the shared command with its
    /// action, as Highlight takes a key in Desk Writer alone.
    fn register(&self) -> impl Iterator<Item = &'static Command> + '_ {
        SHARED
            .iter()
            .filter(|c| c.action.is_none() || self.commands.iter().all(|o| o.action != c.action))
            .chain(self.commands)
    }

    /// The commands of the app: the shared ones it has, then its own.
    pub(crate) fn commands(&self) -> impl Iterator<Item = &'static Command> + '_ {
        self.register().filter(|c| self.has(c.needs))
    }

    /// The command of the app that runs `action`, the detailed name of an
    /// action: its own, or a shared one.
    pub fn command(&self, action: &str) -> Option<&'static Command> {
        self.commands
            .iter()
            .chain(SHARED)
            .find(|c| c.action == Some(action))
    }

    /// The label of the command of the app that runs `action`, or that of
    /// the shared command it takes over when it has none.
    fn label_of(&self, action: &str) -> Option<&'static str> {
        self.command(action)
            .and_then(|c| c.label)
            .or_else(|| shared(action).and_then(|c| c.label))
    }

    /// The item of a menu that runs `action`, a command of the app.
    pub fn item(&self, action: &str) -> gio::MenuItem {
        menu_item(self.label_of(action), action)
    }

    /// The label of the command of the app that runs `action`, in the
    /// language of the interface.
    pub fn label(&self, action: &str) -> String {
        let label = self.label_of(action);
        debug_assert!(label.is_some(), "{action} has no label in the register");
        label.map_or_else(|| action.to_owned(), tr)
    }

    /// The command of the app of the action `name` with `target`, as the
    /// item of a menu holds them: its own, or a shared one.
    pub fn command_of(
        &self,
        name: &str,
        target: Option<&gtk::glib::Variant>,
    ) -> Option<&'static Command> {
        of(self.commands, name, target).or_else(|| of(SHARED, name, target))
    }

    /// Whether the app has the command of the action `name` with `target`,
    /// which a menu that the apps share can hold for another of them.
    pub(crate) fn offers(&self, name: &str, target: Option<&gtk::glib::Variant>) -> bool {
        self.command_of(name, target)
            .or_else(|| self.command_of(name, None))
            .is_none_or(|c| self.has(c.needs))
    }

    /// The item of a menu that runs `action`, a command of the app, under
    /// the label its place gives it, in the language of the interface.
    pub fn item_as(&self, action: &str, label: &str) -> gio::MenuItem {
        debug_assert!(
            self.command(action).is_some(),
            "{action} is not in the register"
        );
        gio::MenuItem::new(Some(label), Some(action))
    }

    /// The rules of the actions of the window, by the name of the action
    /// without its prefix: that of a command of the app that runs it, with
    /// any value (B-168 AC-10).
    pub fn rules(&self) -> std::collections::HashMap<String, When> {
        let mut out = std::collections::HashMap::new();
        for command in self.commands() {
            if let Some(when) = command.when
                && let Some((action, _)) = command
                    .action
                    .and_then(|a| gio::Action::parse_detailed_name(a).ok())
                && let Some(name) = action.strip_prefix("win.")
            {
                out.entry(name.to_owned()).or_insert(when);
            }
        }
        out
    }

    /// The title of the section of what its documents hold.
    pub(crate) fn container_title(&self) -> &'static str {
        match self.container {
            ContainerKind::Pages => n_("Pages"),
            ContainerKind::Sheets => n_("Sheets and Tables"),
            ContainerKind::Slides => n_("Slides"),
        }
    }
}

/// The shared command that runs `action`, the detailed name of an action.
pub fn shared(action: &str) -> Option<&'static Command> {
    SHARED.iter().find(|c| c.action == Some(action))
}

/// The command of `commands` of the action `name` with `target`.
fn of(
    commands: &'static [Command],
    name: &str,
    target: Option<&gtk::glib::Variant>,
) -> Option<&'static Command> {
    commands.iter().find(|c| {
        c.action
            .and_then(|a| gio::Action::parse_detailed_name(a).ok())
            .is_some_and(|(n, t)| n == name && t.as_ref() == target)
    })
}

/// The actions of the items of `menu`, of its sections and of its
/// submenus that are not commands of `profile` (B-168 AC-3). An item of a
/// value of an action, such as a colour of an author, is the command of
/// its action.
pub fn unregistered(profile: &Profile, menu: &gio::MenuModel) -> Vec<String> {
    use gtk::glib;
    use gtk::prelude::*;
    let known = |name: &str, target: Option<&glib::Variant>| {
        profile.command_of(name, target).is_some() || profile.command_of(name, None).is_some()
    };
    let mut out = Vec::new();
    for i in 0..menu.n_items() {
        if let Some(action) = menu
            .item_attribute_value(i, "action", Some(glib::VariantTy::STRING))
            .and_then(|v| v.get::<String>())
        {
            let target = menu.item_attribute_value(i, "target", None);
            if !known(&action, target.as_ref()) {
                out.push(gio::Action::print_detailed_name(&action, target.as_ref()).to_string());
            }
        }
        for link in ["section", "submenu"] {
            if let Some(inner) = menu.item_link(i, link) {
                out.extend(unregistered(profile, &inner));
            }
        }
    }
    out
}

/// The item of a menu that runs `action`, a shared command, with the label
/// the register gives it.
pub fn item(action: &str) -> gio::MenuItem {
    menu_item(shared(action).and_then(|c| c.label), action)
}

/// The item of a menu that runs `action`, a shared command, under the
/// label its place gives it, in the language of the interface: Blank Page
/// in the menu of Add Page inserts a page break, and Slide Number in Desk
/// Slides is the number of the page.
pub fn item_as(action: &str, label: &str) -> gio::MenuItem {
    debug_assert!(shared(action).is_some(), "{action} is not in the register");
    gio::MenuItem::new(Some(label), Some(action))
}

/// The label of the shared command that runs `action`, in the language
/// of the interface: the title of the submenu of the values of an action
/// with a parameter, such as the colours of an author.
pub fn label(action: &str) -> String {
    let label = shared(action).and_then(|c| c.label);
    debug_assert!(label.is_some(), "{action} has no label in the register");
    label.map_or_else(|| action.to_owned(), tr)
}

/// The item of a menu that runs `action`, with `label`. A command without
/// a label fails the tests (B-168 AC-3), and shows its action in a build
/// that leaves them out.
fn menu_item(label: Option<&str>, action: &str) -> gio::MenuItem {
    debug_assert!(label.is_some(), "{action} has no label in the register");
    gio::MenuItem::new(
        Some(&label.map_or_else(|| action.to_owned(), tr)),
        Some(action),
    )
}

/// What is wrong with the register of an app: two commands with one
/// action, two commands that are in the app together with one key, or a
/// key that GTK does not know. A key of the app takes the key from a
/// shared command, as Ctrl+Shift+T is the styles in one app and the table
/// styles in another (B-165 AC-11).
pub fn problems(profile: &Profile) -> Vec<String> {
    let mut out = Vec::new();
    let commands: Vec<&Command> = profile.commands().collect();
    let own = |c: &Command| profile.commands.contains(c);
    let taken: Vec<_> = profile
        .commands
        .iter()
        .flat_map(|c| c.keys)
        .map(|k| parse(k))
        .collect();
    // The keys a command keeps in the app.
    let kept = |c: &Command| -> Vec<_> {
        c.keys
            .iter()
            .map(|k| parse(k))
            .filter(|k| own(c) || !taken.contains(k))
            .collect()
    };
    for (i, command) in commands.iter().enumerate() {
        if let Some(action) = command.action {
            if gtk::gio::Action::parse_detailed_name(action).is_err() {
                out.push(format!("{action} is not an action"));
            }
            if commands[..i].iter().any(|c| c.action == Some(action)) {
                out.push(format!("{action} is in the register twice"));
            }
            // One action is on or off by one rule, whatever its value.
            let name = |a: &str| {
                gtk::gio::Action::parse_detailed_name(a)
                    .ok()
                    .map(|(n, _)| n)
            };
            if command.when.is_some()
                && commands[..i].iter().any(|c| {
                    c.when.is_some_and(|w| Some(w) != command.when)
                        && c.action.and_then(name) == name(action)
                })
            {
                out.push(format!("{action} has two rules"));
            }
        }
        for key in command.keys {
            if parse(key).is_none() {
                out.push(format!("{key} of {} is not a key", command.title()));
            }
            // With Shift the keyboard sends another symbol, and GTK looks
            // for that one: such a key never comes (L-009).
            if let Some(action) = command.action
                && never_comes(key)
                && !SHIFTED.iter().any(|(_, a)| *a == action)
            {
                out.push(format!("{key} of {} never comes", command.title()));
            }
        }
    }
    // The keys the dialog lists, and the keys set as accelerators.
    let bound: Vec<&Command> = profile
        .register()
        .filter(|c| c.action.is_some() && profile.binds(c.needs))
        .collect();
    // Two keys that widgets handle can be one: Home is the start of the
    // line in text, and the first slide with nothing being edited.
    let handled = |c: &Command| c.action.is_none();
    // A command that is off while text is written leaves its key to the
    // text: Ctrl+[ sends an object backward, or takes a step of the indent
    // away.
    let writing = State {
        in_text: true,
        text: true,
        ..State::default()
    };
    let left = |c: &Command, other: &Command| {
        handled(c) && c.section == Text && other.when.is_some_and(|w| !w.holds(&writing))
    };
    let apart = |a: &Command, b: &Command| (handled(a) && handled(b)) || left(a, b) || left(b, a);
    for list in [&commands, &bound] {
        for (i, command) in list.iter().enumerate() {
            for key in kept(command) {
                if let Some(other) = list[..i]
                    .iter()
                    .find(|c| kept(c).contains(&key) && !apart(c, command))
                {
                    let clash = format!("one key runs {} and {}", other.title(), command.title());
                    if !out.contains(&clash) {
                        out.push(clash);
                    }
                }
            }
        }
    }
    out
}

/// Whether `key` is Shift and a digit or a symbol.
fn never_comes(key: &str) -> bool {
    let name = key.rsplit('>').next().unwrap_or(key);
    key.contains("<Shift>")
        && gtk::gdk::Key::from_name(name)
            .and_then(|k| k.to_unicode())
            .is_some_and(|c| !c.is_alphabetic() && !c.is_control())
}

/// A key as GTK writes it, read without GTK running: its modifiers, in
/// order, and the key in lower case. None when a modifier or the key is
/// not one that GTK knows.
fn parse(key: &str) -> Option<(Vec<&'static str>, u32)> {
    let mut rest = key;
    let mut modifiers = Vec::new();
    while let Some(inner) = rest.strip_prefix('<') {
        let (name, after) = inner.split_once('>')?;
        modifiers.push(match name {
            "Control" | "Primary" | "Ctrl" => "Control",
            "Shift" => "Shift",
            "Alt" => "Alt",
            _ => return None,
        });
        rest = after;
    }
    modifiers.sort_unstable();
    let key = gtk::gdk::Key::from_name(rest)?.to_lower();
    Some((modifiers, key.into_glib()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::profile;

    #[test]
    fn b168_ac5_the_shared_register_has_one_command_for_each_key() {
        for container in [
            ContainerKind::Pages,
            ContainerKind::Sheets,
            ContainerKind::Slides,
        ] {
            assert_eq!(problems(&profile("Test", container)), Vec::<String>::new());
        }
        // L-009: with Shift the keyboard sends the symbol above.
        assert!(never_comes("<Control><Shift>0") && never_comes("<Control><Shift>grave"));
        assert!(!never_comes("<Control><Shift>j") && !never_comes("<Control>parenright"));
        assert!(!never_comes("<Control><Shift>Tab"));
    }

    /// B-125-text-panes AC-76 to AC-79: when the commands of the letters are
    /// on, and the keys that the text and the objects share.
    #[test]
    fn t133_s064_the_commands_of_the_letters_need_text() {
        let rules = profile("Test", ContainerKind::Sheets).rules();
        let writing = State {
            in_text: true,
            ..State::default()
        };
        let cells = State {
            objects: 1,
            rows: 1,
            columns: 1,
            cells_look: true,
            ..writing
        };
        let shape = State {
            objects: 1,
            object_text: true,
            ..State::default()
        };
        let line = State {
            object_text: false,
            ..shape
        };
        for (action, in_cells) in [
            ("font-bigger", true),
            ("font-smaller", true),
            ("tighten-spacing", true),
            ("superscript", true),
            ("raise-baseline", true),
            ("text-direction", true),
            ("fonts", true),
            ("colors", true),
            ("paragraph-style", true),
            ("character-style", true),
            ("list-style", false),
            ("columns", false),
        ] {
            let on = [writing, shape, line, cells].map(|state| rules[action].holds(&state));
            assert_eq!(on, [true, true, false, in_cells], "{action}");
        }
        // Full Width needs text that is not of full width already.
        let selected = State {
            text: true,
            widens: true,
            ..writing
        };
        assert!(rules["full-width"].holds(&selected) && !rules["half-width"].holds(&selected));
        // The brackets are of the text only while the objects leave them.
        for action in ["send-backward", "bring-forward"] {
            assert!(!rules[action].holds(&writing), "{action}");
            assert!(rules[action].holds(&line), "{action}");
        }
    }

    /// AC-29 of docs/specs/B-170-one-surface.md.
    #[test]
    fn t172_the_commands_a_sheet_lacks_are_off() {
        let missing = profile("Test", ContainerKind::Sheets).missing();
        for name in ["insert-page-break", "thumbnails", "export-word"] {
            assert!(missing.contains(name), "{name} is off in a sheet");
        }
        for name in ["insert-shape", "duplicate-objects", "group", "cut"] {
            assert!(!missing.contains(name), "{name} works in a sheet");
        }
        for container in [ContainerKind::Pages, ContainerKind::Slides] {
            assert!(profile("Test", container).missing().is_empty());
        }
    }

    #[test]
    fn b168_ac2_a_command_entered_twice_or_a_key_of_two_fails() {
        static TWICE: &[Command] = &[
            Command::run(
                "win.again",
                "Again",
                &["F11"],
                Section::Text,
                Needs::Nothing,
            ),
            Command::run(
                "win.again",
                "Again and again",
                &["F12"],
                Section::Text,
                Needs::Nothing,
            ),
        ];
        // A command of the app takes over the shared command with its
        // action: no problem.
        static OVER: &[Command] = &[Command::run(
            "win.undo",
            "Undo again",
            &["<Control>z"],
            Section::Text,
            Needs::Nothing,
        )];
        static TWO_RULES: &[Command] = &[
            Command::menu("win.value('a')", "A").when(When::Text),
            Command::menu("win.value('b')", "B").when(When::Object),
        ];
        static ONE_KEY: &[Command] = &[
            Command::run(
                "win.one",
                "One",
                &["F12"],
                Section::Container,
                Needs::Nothing,
            ),
            Command::run(
                "win.two",
                "Two",
                &["F12"],
                Section::Container,
                Needs::Nothing,
            ),
        ];
        // A key of the app takes the key of a shared command: no problem.
        static TAKES: &[Command] = &[Command::run(
            "win.table-styles",
            "Table styles",
            &["<Control><Shift>t"],
            Section::Panes,
            Needs::Nothing,
        )];
        let with = |commands: &'static [Command]| Profile {
            commands,
            ..profile("Test", ContainerKind::Pages)
        };
        assert_eq!(
            problems(&with(TWICE)),
            ["win.again is in the register twice"]
        );
        assert!(problems(&with(OVER)).is_empty());
        assert_eq!(problems(&with(TWO_RULES)), ["win.value('b') has two rules"]);
        assert_eq!(problems(&with(ONE_KEY)), ["one key runs One and Two"]);
        assert!(problems(&with(TAKES)).is_empty());
    }

    /// The kinds of selection of the survey of Pages 16.0 that the rules
    /// answer, as the state the window makes for each.
    fn surveyed(selection: &str) -> Option<State> {
        let one = State {
            pages: 1,
            ..State::default()
        };
        Some(match selection {
            "the pointer in the text" => State {
                in_text: true,
                by_page: true,
                ..one
            },
            "a word selected" => State {
                in_text: true,
                text: true,
                ..one
            },
            "nothing selected in a page layout document" => one,
            "a page template being edited" => State {
                templates: true,
                ..one
            },
            _ => surveyed_objects(selection, one)?,
        })
    }

    /// The state with the objects of the survey selected, in the documents
    /// it read them in: each alone on its page, the inline ones in a line
    /// of the body, and the ones selected together in the order they were
    /// added.
    fn surveyed_objects(selection: &str, one: State) -> Option<State> {
        let charts = usize::from(selection.contains("a chart"));
        let object = State {
            objects: 1,
            charts,
            chart_data: charts,
            front: true,
            back: true,
            ..one
        };
        // Those that the survey read moving with the text.
        let moving = State {
            with_text: 1,
            ..object
        };
        let inline = State {
            inline: 1,
            with_text: 1,
            ..object
        };
        Some(match selection {
            "a shape selected" => State {
                shapes: 1,
                flippable: 1,
                styled: 1,
                ..object
            },
            "a line selected" | "a text box selected" => State {
                flippable: 1,
                styled: 1,
                text_box: selection == "a text box selected",
                ..moving
            },
            "a group selected" => State {
                groups: 1,
                flippable: 1,
                back: false,
                ..moving
            },
            "a chart selected" | "an image gallery selected" => State {
                styled: usize::from(selection == "a chart selected"),
                back: false,
                ..moving
            },
            "a masked image selected" => State {
                images: 1,
                masked: 1,
                flippable: 1,
                styled: 1,
                front: false,
                back: false,
                ..moving
            },
            "a movie inline with text selected" => State {
                flippable: 1,
                styled: 1,
                ..inline
            },
            "a sound inline with text selected" => State {
                styled: 1,
                ..inline
            },
            "a movie on the page selected" => State {
                flippable: 1,
                styled: 1,
                ..object
            },
            "an equation on the page selected" => State {
                flippable: 1,
                back: false,
                ..object
            },
            "two shapes selected" => State {
                objects: 2,
                with_text: 2,
                shapes: 2,
                flippable: 2,
                styled: 2,
                back: false,
                ..moving
            },
            "a shape and an image selected" => State {
                objects: 2,
                mixed: true,
                shapes: 1,
                images: 1,
                flippable: 2,
                back: false,
                ..object
            },
            "a shape and an image gallery selected" => State {
                objects: 2,
                mixed: true,
                shapes: 1,
                flippable: 1,
                back: false,
                ..object
            },
            "a shape and a chart selected" => State {
                objects: 2,
                mixed: true,
                shapes: 1,
                flippable: 1,
                front: false,
                back: false,
                ..object
            },
            "an image and a chart selected" | "an image and a table selected" => State {
                objects: 2,
                mixed: true,
                images: 1,
                flippable: 1,
                front: false,
                back: false,
                ..object
            },
            "a table and a chart selected" => State {
                objects: 2,
                mixed: true,
                tables: 1,
                front: false,
                ..object
            },
            "a table, a chart and a shape selected" => State {
                objects: 3,
                mixed: true,
                tables: 1,
                shapes: 1,
                flippable: 1,
                front: false,
                ..object
            },
            "a table, a chart, a shape and an image gallery selected with Select All" => State {
                objects: 4,
                mixed: true,
                tables: 1,
                shapes: 1,
                flippable: 1,
                ..object
            },
            "an object selected" => object,
            "a whole table selected" => State {
                tables: 1,
                back: false,
                ..object
            },
            "a table cell selected" | "a table column selected" | "a table row selected" => {
                let (rows, columns) = match selection {
                    "a table cell selected" => (1, 1),
                    "a table column selected" => (5, 1),
                    _ => (1, 5),
                };
                // The survey was read with words in the headers and in the
                // cells beside the one selected.
                State {
                    tables: 1,
                    in_text: true,
                    text: true,
                    rows,
                    columns,
                    every_row: rows > 1,
                    every_column: columns > 1,
                    row_above: rows * columns == 1,
                    column_before: rows * columns == 1,
                    filled: rows * columns > 1,
                    autofills: rows * columns == 1,
                    ..object
                }
            }
            _ => return None,
        })
    }

    /// The action of the window that an item of a menu of Pages runs, by
    /// the item and the menu it is in.
    fn surveyed_action(menu: &str, item: &str) -> Option<&'static str> {
        if menu.ends_with("Add Link") {
            return Some("insert-link");
        }
        if menu.ends_with("Align Objects") {
            return Some("align-objects");
        }
        if menu.ends_with("Distribute Objects") {
            return ["Horizontally", "Vertically"]
                .contains(&item)
                .then_some("distribute-objects");
        }
        Some(match item {
            "Cut" => "cut",
            "Copy" => "copy",
            "Paste" => "paste",
            "Paste and Match Style" => "paste-match-style",
            "Paste Formula Results" => "paste-formula-results",
            "Duplicate Selection" => "duplicate-objects",
            "Accept Change" => "accept-change",
            "Reject Change" => "reject-change",
            "Remove Highlights and Comments" => "remove-comments",
            "Use Selection for Find" => "use-selection-for-find",
            "Conditional Highlighting…" => "conditional-highlighting",
            "Make Upper Case" => "make-upper-case",
            "Make Lower Case" => "make-lower-case",
            "Capitalize" => "capitalize",
            "Make Characters Full Width" => "full-width",
            "Make Characters Half Width" => "half-width",
            "Tighten" => "tighten-spacing",
            "Reverse Column Order" => "reverse-columns",
            "Loosen" => "loosen-spacing",
            "Superscript" => "superscript",
            "Subscript" => "subscript",
            "Raise" => "raise-baseline",
            "Lower" => "lower-baseline",
            "Highlight" => "insert-highlight",
            "Comment" => "insert-comment",
            "Make Editable" => "make-editable",
            "Reset Text and Object Handles" => "reset-text-handles",
            "Break Apart" => "break-apart",
            "Save to My Shapes" => "save-to-my-shapes",
            "Unite Shapes" | "Intersect Shapes" | "Subtract Shapes" | "Exclude Shapes" => {
                "combine-shapes"
            }
            "Make Sharp Point" => "make-sharp-point",
            "Make Smooth Point" => "make-smooth-point",
            "Make Bézier Point" => "make-bezier-point",
            "Edit Mask" => "edit-mask",
            "Reset Mask" => "unmask",
            "Phonetic Guide Text…" => "phonetic-guide",
            "Remove Phonetic Guide Text" => "remove-phonetic-guide",
            "Bring Forward" => "bring-forward",
            "Bring to Front" => "bring-to-front",
            "Send Backward" => "send-backward",
            "Send to Back" => "send-to-back",
            "Flip Horizontally" => "flip-horizontal",
            "Flip Vertically" => "flip-vertical",
            "Define as Media Placeholder" => "define-media-placeholder",
            "Lock" => "lock",
            "Show Chart Data Editor" => "edit-chart-data",
            "Copy as PDF" => "copy-as-pdf",
            "Chart Type" => "chart-type",
            // The items of the Y2 axis go by the type of the chart, which the
            // window reads (C5-chart-commands AC-4).
            _ if menu.ends_with("Format > Chart") => match item.split_once(' ')?.1 {
                "Title" => "chart-title",
                "Legend" => "chart-legend",
                "Border" => "chart-border",
                "Y Axis Name" => "chart-y-name",
                "Y Axis Labels" => "chart-y-labels",
                "X Axis Name" | "X Axis Title" => "chart-x-name",
                "X Axis Labels" => "chart-x-labels",
                "Series Names" => "chart-series-names",
                "Series Value Labels" => "chart-value-labels",
                _ => return None,
            },
            "Unlock" => "unlock",
            "Group" => "group",
            "Ungroup" => "ungroup",
            "Move Object to Section Layout" | "Move Objects to Section Layout" => "move-to-master",
            "Show Next Comment or Change" => "next-comment",
            "Show Previous Comment or Change" => "previous-comment",
            "First Page" | "Last Page" => "go-to-page-end",
            "Column Break" => "insert-column-break",
            "Page Number" => "insert-page-number",
            "Page Count" => "insert-page-count",
            "Date & Time" => "insert-date",
            "Footnote" => "insert-note",
            "Image Gallery" => "insert-image-gallery",
            "Record Audio" => "record-audio",
            "Copy Style" => "copy-style",
            "Paste Style" => "paste-style",
            "Merge Cells" => "table-merge-cells",
            "Autofill" => "table-autofill",
            "Autofill Down" => "table-fill-down",
            "Autofill Right" => "table-fill-right",
            "Autofill Left" => "table-fill-left",
            "Autofill Up" => "table-fill-up",
            "Autofill from Row Above" => "table-fill-from-above",
            "Autofill from Column Before" => "table-fill-from-before",
            "Unmerge Cells" => "table-unmerge-cells",
            "Resize Row to Fit Content" | "Resize Rows to Fit Content" => "table-fit-row",
            "Resize Column to Fit Content" | "Resize Columns to Fit Content" => "table-fit-column",
            "Add Row Above" | "Add Rows Above" => "table-add-row-above",
            "Add Row Below" | "Add Rows Below" => "table-add-row-below",
            "Add Column Before" | "Add Columns Before" => "table-add-column-before",
            "Add Column After" | "Add Columns After" => "table-add-column-after",
            "Delete Row" | "Delete Rows" => "table-delete-row",
            "Delete Column" | "Delete Columns" => "table-delete-column",
            "Clear All" => "table-clear-cells",
            "Reverse Table Direction" => "table-reverse",
            _ if menu.ends_with("Table > Select") => "table-select",
            "Distribute Rows Evenly" => "table-distribute-rows",
            "Distribute Columns Evenly" => "table-distribute-columns",
            "Section Break" => "insert-section-break",
            "Page Break" => "insert-page-break",
            "Equation…" => "insert-equation",
            "Reapply Page Template" => "reapply-page-template",
            "Next Page" | "Previous Page" => "navigate",
            "Zoom to Selection" => "zoom-to-selection",
            "Align Left" | "Center" | "Align Right" | "Justify" => "align",
            "Auto-align Table Cell" => "table-auto-align",
            "Bookmark" => "insert-bookmark",
            "Add Link" => "insert-link",
            "Edit Link" => "edit-link",
            "Remove Link" => "remove-link",
            "Table of Contents > Document and Section" => "insert-toc-in",
            "Set as Default Text Box Appearance" => "default-text-box",
            "Mail Merge…" => "mail-merge",
            "Mail Merge Field > the fields" => "insert-merge-field",
            "Create Style" | "Create Shape Style" => "new-object-style",
            _ => return None,
        })
    }

    #[test]
    fn b249_ac3_rows_and_columns_need_cells_and_leave_alt_to_objects() {
        // With a shape selected, Option and an arrow copy it (OBJ-22): the
        // commands of rows and columns, which have those keys, are off.
        let rules = crate::profile::tests::profile("Pages", ContainerKind::Pages).rules();
        let shape = State {
            objects: 1,
            shapes: 1,
            ..State::default()
        };
        let cell = State {
            in_text: true,
            rows: 1,
            columns: 1,
            sorts: true,
            cells_look: true,
            ..State::default()
        };
        for action in [
            "table-add-row-above",
            "table-add-row-below",
            "table-add-column-before",
            "table-add-column-after",
            "table-delete-row",
            "table-delete-column",
            "table-clear-cells",
            "table-auto-align",
            "table-sort-ascending",
            "table-sort-descending",
        ] {
            assert!(!rules[action].holds(&shape), "{action} with a shape");
            assert!(rules[action].holds(&cell), "{action} in a cell");
        }
    }

    #[test]
    fn b170_ac35_a_placeholder_is_a_text_box_the_text_of_a_shape_or_media_alone() {
        let state = |change: fn(&mut State)| {
            let mut state = State::default();
            change(&mut state);
            (
                When::TextPlaceholder.holds(&state),
                When::MediaPlaceholder.holds(&state),
            )
        };
        assert_eq!(state(|_| {}), (false, false));
        assert_eq!(state(|s| s.text_box = true), (true, false));
        assert_eq!(state(|s| s.box_text = true), (true, false));
        assert_eq!(state(|s| (s.objects, s.images) = (1, 1)), (false, true));
        assert_eq!(
            state(|s| (s.objects, s.images, s.media) = (3, 1, 2)),
            (false, true)
        );
        // A shape among the media.
        assert_eq!(state(|s| (s.objects, s.images) = (2, 1)), (false, false));
    }

    #[test]
    fn b124_ac2_a_sound_is_in_no_group() {
        let state = |sounds| State {
            objects: 2,
            sounds,
            ..State::default()
        };
        // NS-1718.
        assert!(When::Objects.holds(&state(0)) && !When::Objects.holds(&state(1)));
    }

    #[test]
    fn b168_ac9_distribute_needs_three_objects() {
        let rules = crate::profile::tests::profile("Pages", ContainerKind::Pages).rules();
        let holds = |objects| {
            rules["distribute-objects"].holds(&State {
                objects,
                ..State::default()
            })
        };
        // PS-3198.
        assert!(!holds(1) && !holds(2) && holds(3));
    }

    #[test]
    fn b168_ac9_mail_merge_its_fields_and_create_style_have_rules() {
        // Read on the Mac on 20 December 2026 (PS-1195, PS-3264, PS-2956):
        // b168_ac11 checks each against the rows of the survey.
        let rules = crate::profile::tests::profile("Pages", ContainerKind::Pages).rules();
        for action in [
            "mail-merge",
            "insert-merge-field",
            "insert-sender-field",
            "new-object-style",
            "new-character-style",
        ] {
            assert!(rules.contains_key(action), "{action} has no rule");
        }
    }

    #[test]
    fn b168_ac11_the_rules_turn_commands_on_and_off_as_pages_does() {
        // Each row of the state of the menus of Pages 16.0 for a kind of
        // selection the rules answer, whose item runs a command with a
        // rule, says whether the item is on or off; the rule says the
        // same, and B-135 no longer owns the row (PXV-62).
        let rules = crate::profile::tests::profile("Pages", ContainerKind::Pages).rules();
        let survey = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/pages-survey.tsv"
        ))
        .unwrap();
        let mut checked = 0;
        let mut wrong = Vec::new();
        for line in survey.lines().filter(|l| l.starts_with("PS-")) {
            let row: Vec<&str> = line.split('\t').collect();
            let (id, place, item, scope, backlog) = (row[0], row[1], row[2], row[4], row[9]);
            let Some(rest) = place.strip_prefix("Menu state with ") else {
                continue;
            };
            let Some((selection, menu)) = rest.split_once(": ") else {
                continue;
            };
            let (Some(state), "In") = (surveyed(selection), scope) else {
                continue;
            };
            let Some((name, said)) = item.split_once(" (") else {
                continue;
            };
            // The title of a submenu may be on over items that are off, so
            // its row counts when it says that Desk does the same.
            let submenu = said.strip_prefix("submenu, ");
            if submenu.is_some() && row[7] != "same" {
                continue;
            }
            let said = submenu.unwrap_or(said);
            let on = match said.split([' ', ',', ':', ')']).next() {
                Some("on") => true,
                Some("off") => false,
                _ => continue,
            };
            let Some(action) = surveyed_action(menu, name) else {
                continue;
            };
            let Some(&when) = rules.get(action) else {
                continue;
            };
            // With objects, a row that another item of the backlog owns
            // differs for a reason of its own, a feature Desk lacks or has
            // otherwise; with text, every row is checked.
            if !["B-135", "-"].contains(&backlog)
                && surveyed_objects(selection, State::default()).is_some()
            {
                continue;
            }
            checked += 1;
            if when.holds(&state) != on {
                wrong.push(format!("{id}: {name} {on} with {selection}, {when:?}"));
            } else if backlog == "B-135" {
                wrong.push(format!("{id} is answered, and B-135 still owns it"));
            }
        }
        assert_eq!(wrong, Vec::<String>::new());
        assert!(checked >= 100, "{checked}");
    }
}

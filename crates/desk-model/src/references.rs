// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The formulas that read the tables of a document, and how they follow them
//! (T108).

use std::collections::HashMap;
use std::sync::Arc;

use desk_table::{
    Area, Axis, Book, BookTable, CellRef, Content, ErrorKind, Expr, Formula, LineChange, Locale,
    MAX_CELLS, Names, Reason, TableName, Values, calculation, cells_text, map_rule_references, now,
};

use crate::chart_cells::{ChartAt, charts_of};
use crate::sheets::same_name;
use crate::{
    Anchor, Chart, Document, Edit, ModelError, NodeId, Object, ObjectKind, Op, RichText, Table,
};

/// A table of a document, with the object that is it and where it is.
pub(crate) struct Held<'a> {
    pub(crate) id: NodeId,
    pub(crate) on: u32,
    sheet: Option<&'a str>,
    pub(crate) table: &'a Arc<Table>,
}

/// The tables of an object: itself, or those of a group.
fn add_tables<'a>(object: &'a Object, on: u32, sheet: Option<&'a str>, out: &mut Vec<Held<'a>>) {
    match &object.kind {
        ObjectKind::Table(table) => out.push(Held {
            id: object.id,
            on,
            sheet,
            table,
        }),
        ObjectKind::Group(members) => {
            for member in members.iter() {
                add_tables(member, on, sheet, out);
            }
        }
        _ => {}
    }
}

/// The tables of a document, in its order.
pub(crate) struct Tables<'a> {
    pub(crate) held: Vec<Held<'a>>,
    pub(crate) book: Book<'a, RichText>,
}

impl<'a> Tables<'a> {
    pub(crate) fn of(document: &'a Document) -> Self {
        let sheets: HashMap<NodeId, (u32, &str)> = (document.sheets().into_iter().flatten())
            .zip(0..)
            .map(|(sheet, at)| (sheet.id, (at, sheet.name.as_str())))
            .collect();
        let mut held = Vec::new();
        for object in document.objects().iter() {
            let (on, sheet) = match object.anchor {
                Anchor::Page(page) => (page.saturating_add(1), None),
                Anchor::Sheet(id) => sheets.get(&id).map_or((0, None), |(at, n)| (*at, Some(*n))),
                _ => (0, None),
            };
            add_tables(object, on, sheet, &mut held);
        }
        // Those of the first sheets first, whatever the order of the objects.
        held.sort_by_key(|table| table.on);
        let book = Book::new(held.iter().map(|table| BookTable {
            on: table.on,
            sheet: table.sheet,
            table: table.table,
            kept: Some(table.table),
        }));
        Self { held, book }
    }

    fn place_of(&self, id: NodeId) -> Option<usize> {
        self.held.iter().position(|table| table.id == id)
    }

    /// The name that a formula of a table reads another one by: with its
    /// sheet when it is on another one.
    fn name_from(&self, from: usize, to: usize) -> Option<TableName> {
        self.name_on(Some(self.held.get(from)?.on), to)
    }

    /// The same for what is on a sheet and is no table; none is on every
    /// sheet, and a table has its whole name.
    pub(crate) fn name_on(&self, on: Option<u32>, to: usize) -> Option<TableName> {
        let to = self.held.get(to)?;
        let other = to.sheet.filter(|_| on != Some(to.on));
        Some(TableName {
            sheet: other.map(str::to_owned),
            table: to.table.name.clone(),
        })
    }

    /// What names some cells of a table in a formula of another one, or of
    /// the same.
    fn read_from(&self, from: usize, to: usize, part: Expr) -> Option<Expr> {
        if from == to || matches!(part, Expr::Error(_)) {
            return Some(part);
        }
        Some(Expr::Of(
            Box::new(self.name_from(from, to)?),
            Box::new(part),
        ))
    }
}

impl Document {
    /// The values of the cells of a table of the document, with what its
    /// formulas read in the others (T108). `table` may be another state of
    /// one of them, as while it is being resized, which the document has
    /// under the same name.
    pub fn table_values(&self, table: &Table, now: f64, locale: &Locale) -> Arc<Values> {
        if !table.has_links() {
            return Arc::new(table.values(now, locale));
        }
        let (book, at) = self.book_with(table, None);
        book.values(at, now, locale)
    }

    /// The tables of the document with one in its place, and that place: that
    /// of the object given, that of the table itself, or that of one with its
    /// name and its size.
    fn book_with<'a>(
        &'a self,
        table: &'a Table,
        id: Option<NodeId>,
    ) -> (Book<'a, RichText>, usize) {
        let tables = Tables::of(self);
        let is = |held: &Held<'_>| std::ptr::eq(Arc::as_ptr(held.table), table);
        if let Some(at) = tables.held.iter().position(is) {
            return (tables.book, at);
        }
        let size = |table: &Table| (table.rows(), table.cols());
        let named =
            |held: &Held<'_>| held.table.name == table.name && size(held.table) == size(table);
        let at = match id {
            Some(id) => tables.place_of(id),
            None => tables.held.iter().position(named),
        };
        let mut places: Vec<BookTable<'_, RichText>> = tables
            .held
            .iter()
            .map(|held| BookTable {
                on: held.on,
                sheet: held.sheet,
                table: held.table,
                kept: Some(held.table),
            })
            .collect();
        let place = |on, sheet| BookTable {
            on,
            sheet,
            table,
            kept: None,
        };
        let at = match at {
            Some(at) => {
                places[at] = place(places[at].on, places[at].sheet);
                at
            }
            None => {
                places.push(place(0, None));
                places.len() - 1
            }
        };
        (Book::new(places), at)
    }

    /// Why a cell of a table of the document has an error, or what its formula
    /// warns of (T109).
    pub fn formula_reason(
        &self,
        table: &Table,
        (row, col): (u32, u32),
        now: f64,
        locale: &Locale,
    ) -> Option<Reason> {
        let (book, at) = self.book_with(table, None);
        book.reason((at, row, col), now, locale)
    }

    /// What a formula typed in a cell of a table gives, or a `part` of it, both
    /// with their `=`, with nothing changed (NS-0733, NS-0734).
    pub fn formula_result(
        &self,
        id: NodeId,
        (row, col): (u32, u32),
        typed: &str,
        part: Option<&str>,
        locale: &Locale,
    ) -> Option<Result<String, Reason>> {
        let ObjectKind::Table(table) = &self.objects().get(id)?.kind else {
            return None;
        };
        // shortcut: the whole table is computed at each change, until B-390
        let mut table = Table::clone(table);
        table.get(row, col)?;
        table.cell_mut(row, col).content = Content::Formula(self.typed_formula(id, typed));
        let part = part.map(|part| self.typed_formula(id, part));
        let (book, at) = self.book_with(&table, Some(id));
        Some(book.result((at, row, col), part.as_deref(), now(), locale))
    }

    /// What the instant calculations named give for some cells of a table; none
    /// for one that cannot compute them (T008, T105-quick-formulas AC-8).
    pub fn calculations(
        &self,
        id: NodeId,
        cells: &[Area],
        names: &[String],
    ) -> Vec<Option<String>> {
        let tables = Tables::of(self);
        let Some(at) = tables.place_of(id) else {
            return vec![None; names.len()];
        };
        let cells: Vec<String> = cells.iter().map(cells_text).collect();
        let formulas: Vec<String> = names.iter().map(|name| calculation(name, &cells)).collect();
        (tables.book).calculations(at, &formulas, now(), &self.locale())
    }

    /// A formula typed in a table as the document keeps it: with the cells that
    /// the names of headers stand for, the table of what only another one
    /// names, the sheet of a table of another one, and no name of its own table
    /// (T108-references AC-5, AC-7, AC-8). The text itself when it is no
    /// formula, or one with nothing to change.
    pub fn typed_formula(&self, table: NodeId, text: &str) -> String {
        let formula = text
            .trim_start()
            .starts_with('=')
            .then(|| Formula::parse(text));
        let Some(Ok(formula)) = formula else {
            return text.to_owned();
        };
        let Some(mut names) = self.formula_names(table) else {
            return text.to_owned();
        };
        let changed = formula.map_references(&mut |table, part| names.kept_in(table, part));
        if changed == formula {
            text.to_owned()
        } else {
            changed.to_string()
        }
    }

    /// What the parts of the formulas of a table name, for their editor; none
    /// when the document has no such table.
    pub fn formula_names(&self, table: NodeId) -> Option<FormulaNames<'_>> {
        let tables = Tables::of(self);
        let at = tables.place_of(table)?;
        Some(FormulaNames {
            on: tables.held.get(at).map(|table| table.on),
            tables,
            at: Some(at),
            names: HashMap::new(),
        })
    }

    /// What the references of a chart name, from the sheet that it is on; none
    /// has the whole name of each table.
    pub(crate) fn chart_names(&self, on: Option<u32>) -> FormulaNames<'_> {
        FormulaNames {
            tables: Tables::of(self),
            on,
            at: None,
            names: HashMap::new(),
        }
    }
}

/// What the parts of the formulas of a table name, and how they are named
/// (T103-formula-editor).
pub struct FormulaNames<'a> {
    pub(crate) tables: Tables<'a>,
    /// Where the formulas are.
    on: Option<u32>,
    /// The table of the formulas; none for the references of a chart.
    at: Option<usize>,
    /// The headers of the tables that they name, once they do.
    names: HashMap<usize, Names>,
}

/// The name of a table and the cells named in it.
fn apart_of(part: &Expr) -> (Option<&TableName>, &Expr) {
    match part {
        Expr::Of(table, part) => (Some(table), part),
        part => (None, part),
    }
}

impl FormulaNames<'_> {
    /// A table and the names of its headers.
    fn of(&mut self, at: usize) -> Option<(&Table, &Names)> {
        let table = self.tables.held.get(at)?.table;
        let names = self.names.entry(at).or_insert_with(|| Names::of(table));
        Some((table, names))
    }

    /// What a name of a header of a table stands for there.
    fn header(&mut self, at: usize, part: &Expr) -> Option<Expr> {
        let (_, names) = self.of(at)?;
        names.located(part).or_else(|| names.spelled(part))
    }

    /// A reference as the document keeps it, if that is not as it is.
    fn kept_in(&mut self, table: Option<&TableName>, part: &Expr) -> Option<Expr> {
        if let Some(name) = table {
            let of = self.tables.book.find_on(self.on, name)?;
            let part = self.header(of, part).unwrap_or_else(|| part.clone());
            return self.named_from(of, part);
        }
        let at = self.at?;
        if let Some(part) = self.header(at, part) {
            return Some(part);
        }
        // A header that only one other table has names that table.
        if !matches!(part, Expr::Header(_)) {
            return None;
        }
        let others = (0..self.tables.held.len()).filter(|other| *other != at);
        let mut found = others.filter_map(|other| Some((other, self.header(other, part)?)));
        let ((of, part), None) = (found.next()?, found.next()) else {
            return None;
        };
        self.named_from(of, part)
    }

    /// Cells of a table as the formulas name them: with its name when it is
    /// another one.
    fn named_from(&self, of: usize, part: Expr) -> Option<Expr> {
        if Some(of) == self.at {
            return Some(part);
        }
        let name = self.tables.name_on(self.on, of)?;
        Some(Expr::Of(Box::new(name), Box::new(part)))
    }

    /// A reference as the document keeps it.
    pub fn kept(&mut self, part: &Expr) -> Expr {
        let (table, own) = apart_of(part);
        self.kept_in(table, own).unwrap_or_else(|| part.clone())
    }

    /// The cells that a reference names, with their table; none for one that
    /// names nothing.
    pub fn cells(&mut self, part: &Expr) -> Option<(NodeId, Area)> {
        let part = self.kept(part);
        let (table, own) = apart_of(&part);
        let of = match table {
            Some(name) => self.tables.book.find_on(self.on, name)?,
            None => self.at?,
        };
        let id = self.tables.held.get(of)?.id;
        let (table, names) = self.of(of)?;
        let (a, b) = match table.cells_named(names, own) {
            Expr::Cell(a) | Expr::Spilled(a) => (a, a),
            Expr::Range(a, b) => (a, b),
            _ => return None,
        };
        let area = Area::between((a.row, a.col), (b.row, b.col));
        (area.row_end() <= table.rows() && area.col_end() <= table.cols()).then_some((id, area))
    }

    /// A reference by the texts of its headers, when they name it and nothing
    /// else (NFOR-10); as it is kept when they do not. The name of another
    /// table goes with them only when they do not tell which it is.
    pub fn labelled(&mut self, part: &Expr) -> Expr {
        let part = self.kept(part);
        let (table, own) = apart_of(&part);
        let of = match table {
            Some(name) => self.tables.book.find_on(self.on, name),
            None => self.at,
        };
        let label = of
            .and_then(|of| self.of(of)?.1.label(own))
            .map(Expr::Header);
        match (label, table) {
            (Some(label), Some(name)) if self.kept_in(None, &label).as_ref() != Some(&part) => {
                Expr::Of(Box::new(name.clone()), Box::new(label))
            }
            (Some(label), _) => label,
            (None, _) => part.clone(),
        }
    }

    /// The reference that names some cells of a table: a cell, a range, or
    /// whole rows or columns. None for a table whose name is that of another
    /// one before it.
    pub fn naming(&mut self, table: NodeId, area: Area, whole: Option<Axis>) -> Option<Expr> {
        let of = self.tables.place_of(table)?;
        let first = CellRef::new(area.col, area.row);
        let last = CellRef::new(area.col_end() - 1, area.row_end() - 1);
        let part = match whole {
            Some(Axis::Columns) => self.of(of)?.1.letters(first.col, last.col),
            Some(Axis::Rows) => {
                let line = |cell: CellRef| CellRef {
                    col_abs: true,
                    ..CellRef::new(0, cell.row)
                };
                Expr::Lines(Axis::Rows, line(first), line(last))
            }
            None if self.of(of)?.0.span(area.row, area.col) == area => Expr::Cell(first),
            None => Expr::Range(first, last),
        };
        let part = self.named_from(of, part)?;
        let found = match apart_of(&part).0 {
            Some(name) => self.tables.book.find_on(self.on, name),
            None => Some(of),
        };
        (found == Some(of)).then_some(part)
    }
}

/// What the formulas of a table read, as cells: programs that know no names of
/// headers, nor tables inside a sheet, need them so.
pub struct FormulaCells<'a> {
    table: &'a Table,
    /// The names of its headers, once a formula has one.
    own: Option<Names>,
    /// The tables of the document, when its formulas read others, with its
    /// place and the names of the headers of those that they name.
    others: Option<(Tables<'a>, usize)>,
    names: HashMap<usize, Names>,
}

impl Document {
    /// What the formulas of one of its tables read.
    pub fn formula_cells<'a>(&'a self, table: &'a Table) -> FormulaCells<'a> {
        let others = table.has_links().then(|| {
            let tables = Tables::of(self);
            let is = |held: &Held<'_>| std::ptr::eq(Arc::as_ptr(held.table), table);
            let at = tables.held.iter().position(is);
            at.map(|at| (tables, at))
        });
        FormulaCells {
            table,
            own: None,
            others: others.flatten(),
            names: HashMap::new(),
        }
    }
}

impl FormulaCells<'_> {
    /// A formula of the table with the cells that its headers and its whole
    /// rows and columns stand for. A table has its whole name, with the sheet
    /// that it is on; one that is not there stays as it is.
    pub fn of(&mut self, formula: &Formula) -> Formula {
        formula.map_references(&mut |name, part| {
            let named = matches!(part, Expr::Header(_) | Expr::Lines(..));
            let Some(name) = name else {
                let names = named.then(|| self.own.get_or_insert_with(|| Names::of(self.table)))?;
                return Some(self.table.cells_named(names, part));
            };
            let (tables, at) = self.others.as_ref()?;
            let of = tables.book.find(*at, name)?;
            let held = tables.held.get(of)?;
            let part = if named {
                let names = self.names.entry(of);
                held.table
                    .cells_named(names.or_insert_with(|| Names::of(held.table)), part)
            } else {
                part.clone()
            };
            if let Expr::Error(_) = part {
                return Some(part);
            }
            let name = TableName {
                sheet: held.sheet.map(str::to_owned),
                table: held.table.name.clone(),
            };
            Some(Expr::Of(Box::new(name), Box::new(part)))
        })
    }
}

/// Cells of a table that went to another one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Carried {
    from: NodeId,
    area: Area,
    to: NodeId,
    at: (u32, u32),
}

impl Carried {
    /// Where a cell of the other table was.
    fn source(&self, (row, col): (u32, u32)) -> Option<(u32, u32)> {
        let row = row.checked_sub(self.at.0).filter(|r| *r < self.area.rows)?;
        let col = col.checked_sub(self.at.1).filter(|c| *c < self.area.cols)?;
        Some((self.area.row + row, self.area.col + col))
    }

    /// What names some of the cells that went, where they are now; none for
    /// other cells.
    fn follow(&self, part: &Expr) -> Option<Expr> {
        let place = |(row, col)| CellRef::new(col, row);
        let first = place((self.area.row, self.area.col));
        let size = (self.area.rows, self.area.cols);
        // Cells that went to where they were count too, in the other table.
        let away = CellRef::new(self.at.1 + MAX_CELLS, self.at.0 + MAX_CELLS);
        let part = Formula { expr: part.clone() };
        let gone = part.carried(first, size, away);
        (gone != part).then(|| part.carried(first, size, place(self.at)).expr)
    }
}

/// How a table that formulas read changed in an action.
struct Followed {
    lines: Vec<LineChange>,
    /// The names of its headers before and now, when one names nothing now.
    names: Option<(Names, Names)>,
}

impl Followed {
    /// What names some cells of the table in one of its own formulas, once it
    /// changed; none when it stays.
    fn renamed(&self, part: &Expr) -> Option<Expr> {
        let (old, new) = self.names.as_ref()?;
        old.renamed(new, &self.lines, part)
    }

    /// The same in a formula of another table, whose cells move here too.
    fn follow(&self, part: &Expr) -> Expr {
        if let Some(part) = self.renamed(part) {
            return part;
        }
        let part = Formula { expr: part.clone() };
        let now = |part: Formula, change: &LineChange| change.follow(&part);
        self.lines.iter().fold(part, now).expr
    }
}

/// An object whose tables that read others are in memory of their own: a copy
/// of one, with the same formulas, may read other tables from another sheet.
pub(crate) fn apart(mut object: Object) -> Object {
    match &mut object.kind {
        ObjectKind::Table(table) if table.has_links() => {
            *table = Arc::new(Table::clone(table));
        }
        ObjectKind::Group(members) => *members = members.iter().cloned().map(apart).collect(),
        _ => {}
    }
    object
}

/// Puts a table in an object, or in one of a group.
fn with_table(object: &Object, id: NodeId, table: &Arc<Table>) -> Object {
    let mut object = object.clone();
    match &mut object.kind {
        ObjectKind::Table(own) if object.id == id => *own = table.clone(),
        ObjectKind::Group(members) => {
            let changed = members.iter().map(|member| with_table(member, id, table));
            *members = changed.collect();
        }
        _ => {}
    }
    object
}

impl Edit {
    /// Says that the cells of `area` of a table went to another one, from
    /// `at` on, both changed in this edit already: their formulas keep reading
    /// the same cells, and those that read them follow them.
    pub fn carry_formulas(&mut self, from: NodeId, area: Area, to: NodeId, at: (u32, u32)) {
        self.carried = Some(Carried { from, area, to, at });
    }

    /// Takes the formulas of the tables along when the rows, the columns, the
    /// headers or the names of those that they read changed since `before`, in
    /// the same step of the history (T108-references AC-13, AC-14).
    pub(crate) fn follow_tables(&mut self, before: &Document) -> Result<(), ModelError> {
        let touched = |op: &Op| match op {
            Op::ReplaceObject { object } | Op::InsertObject { object, .. } => match &object.kind {
                ObjectKind::Table(_) | ObjectKind::Group(_) => true,
                ObjectKind::Chart(chart) => chart.cells.is_some(),
                _ => false,
            },
            Op::RemoveObject { .. } | Op::ReplaceSheet { .. } | Op::MoveSheet { .. } => true,
            _ => false,
        };
        if !self.has_op(touched) {
            return Ok(());
        }
        let (was, now) = (Tables::of(before), Tables::of(self.document()));
        let places = |tables: &Tables<'_>| -> HashMap<NodeId, usize> {
            let ids = tables.held.iter().map(|table| table.id);
            ids.zip(0..).collect()
        };
        let (old_places, new_places) = (places(&was), places(&now));
        let mut followed: HashMap<NodeId, Followed> = HashMap::new();
        for held in &now.held {
            let old = old_places.get(&held.id).and_then(|at| was.held.get(*at));
            let Some(old) = old.filter(|old| !Arc::ptr_eq(old.table, held.table)) else {
                continue;
            };
            let lines = held.table.changes_since(old.table);
            let names = held.table.names_lost(old.table);
            if !lines.is_empty() || names.is_some() {
                followed.insert(held.id, Followed { lines, names });
            }
        }
        let name = |held: &Held<'_>| (held.id, held.on, held.sheet.map(str::to_owned));
        let same = |a: &Held<'_>, b: &Held<'_>| {
            name(a) == name(b) && same_name(&a.table.name, &b.table.name)
        };
        let named = was.held.len() == now.held.len()
            && was.held.iter().zip(&now.held).all(|(a, b)| same(a, b));
        let carried = self.carried;
        let mut changed_charts = Vec::new();
        let was_charts: HashMap<NodeId, ChartAt<'_>> = charts_of(before)
            .into_iter()
            .map(|chart| (chart.id, chart))
            .collect();
        for chart in charts_of(self.document()) {
            let Some(old) = was_charts.get(&chart.id) else {
                // One put back from the clipboard when its tables are gone.
                if !chart.reads(|name| now.book.find_on(Some(chart.on), name).is_some()) {
                    let mut new = Chart::clone(chart.chart);
                    new.leave_cells();
                    changed_charts.push((chart.id, new));
                }
                continue;
            };
            if named && followed.is_empty() && carried.is_none() && old.on == chart.on {
                continue;
            }
            let mut follow = |name: Option<&TableName>, part: &Expr| {
                let id = was.held.get(was.book.find_on(Some(old.on), name?)?)?.id;
                let went = carried.filter(|carried| carried.from == id);
                let went = went.and_then(|carried| Some((carried.to, carried.follow(part)?)));
                let (id, part) = went.unwrap_or_else(|| match followed.get(&id) {
                    Some(followed) => (id, followed.follow(part)),
                    None => (id, part.clone()),
                });
                if let Expr::Error(_) = part {
                    return Some(part);
                }
                // The cells of a table that went leave the chart.
                let Some(&of) = new_places.get(&id) else {
                    return Some(Expr::Error(ErrorKind::Reference));
                };
                let name = now.name_on(Some(chart.on), of)?;
                Some(Expr::Of(Box::new(name), Box::new(part)))
            };
            let mut new = Chart::clone(chart.chart);
            crate::chart_cells::follow(&mut new, &mut follow);
            if new != **chart.chart {
                changed_charts.push((chart.id, new));
            }
        }
        if named && followed.is_empty() && carried.is_none() {
            return self.put_charts(changed_charts);
        }
        let mut changed: Vec<(NodeId, Arc<Table>)> = Vec::new();
        for (at, held) in now.held.iter().enumerate() {
            let own = followed.get(&held.id);
            let renames = own.is_some_and(|own| own.names.is_some());
            let gets = carried.filter(|carried| carried.to == held.id);
            let all = renames || gets.is_some() || carried.is_some_and(|c| c.from == held.id);
            if !all && !held.table.has_links() {
                continue;
            }
            // A copy reads what the table that it is of reads.
            let source = self.copied.get(&held.id).unwrap_or(&held.id);
            let Some(old) = old_places.get(source).copied() else {
                continue;
            };
            // `old` is the table where the formula was.
            let follow = |formula: &Formula, old: usize| {
                formula.map_references(&mut |name, part| {
                    let id = match name {
                        Some(name) => was.held.get(was.book.find(old, name)?)?.id,
                        None => was.held.get(old)?.id,
                    };
                    let went = carried.filter(|carried| carried.from == id);
                    if let Some((went, part)) = went.and_then(|c| Some((c, c.follow(part)?))) {
                        return now.read_from(at, *new_places.get(&went.to)?, part);
                    }
                    let Some(name) = name else {
                        if old_places.get(source) == Some(&old) {
                            return own?.renamed(part);
                        }
                        let part = match followed.get(&id) {
                            Some(followed) => followed.follow(part),
                            None => part.clone(),
                        };
                        return now.read_from(at, *new_places.get(&id)?, part);
                    };
                    let Some(&of) = new_places.get(&id) else {
                        // No other table of its name takes its place.
                        now.book.find(at, name)?;
                        let sheet = was.held.get(old)?.sheet.map(str::to_owned);
                        let name = TableName {
                            sheet: name.sheet.clone().or(sheet),
                            table: name.table.clone(),
                        };
                        return Some(Expr::Of(Box::new(name), Box::new(part.clone())));
                    };
                    let part = match followed.get(&id) {
                        Some(followed) => followed.follow(part),
                        None => part.clone(),
                    };
                    if let Expr::Error(_) = part {
                        return Some(part);
                    }
                    if of == at && old_places.get(source) != Some(&old) {
                        return Some(part);
                    }
                    let name = if now.book.find(at, name) == Some(of) {
                        name.clone()
                    } else {
                        now.name_from(at, of)?
                    };
                    Some(Expr::Of(Box::new(name), Box::new(part)))
                })
            };
            let mut table: Option<Table> = None;
            for (row, col) in held.table.formulas() {
                let Content::Formula(text) = &held.table.cell(row, col).content else {
                    continue;
                };
                if !all && !text.contains("::") {
                    continue;
                }
                // A formula that went to this table, as it was in the other.
                let went = gets.and_then(|carried| {
                    let (row, col) = carried.source((row, col))?;
                    let old = old_places.get(&carried.from).copied()?;
                    match &was.held.get(old)?.table.get(row, col)?.content {
                        Content::Formula(text) => Some((text, old)),
                        _ => None,
                    }
                });
                let (kept, old) = went.unwrap_or((text, old));
                let Ok(formula) = Formula::parse(kept) else {
                    continue;
                };
                // One that reads what it did stays as it was typed.
                let new = Some(follow(&formula, old)).filter(|new| *new != formula);
                let new = new.map_or_else(|| kept.clone(), |new| new.to_string());
                if new != *text {
                    let table = table.get_or_insert_with(|| Table::clone(held.table));
                    table.set_content(row, col, Content::Formula(new));
                }
            }
            // The rules of the cells follow theirs in the same way.
            for (row, col) in held.table.cells_with_references() {
                let went = gets.and_then(|carried| {
                    let (row, col) = carried.source((row, col))?;
                    let old = old_places.get(&carried.from).copied()?;
                    Some((was.held.get(old)?.table.get(row, col)?, old))
                });
                let own = held.table.cell(row, col);
                let (kept, old) = went.unwrap_or((own, old));
                let new = map_rule_references(&kept.rules, &mut |expr| {
                    follow(&Formula { expr }, old).expr
                });
                if new != own.rules {
                    let table = table.get_or_insert_with(|| Table::clone(held.table));
                    table.cell_mut(row, col).rules = new;
                }
            }
            changed.extend(table.map(|table| (held.id, Arc::new(table))));
        }
        for (id, table) in changed {
            let objects = self.document().objects();
            let top = objects.group_of(id).or_else(|| objects.get(id)).cloned();
            if let Some(object) = top {
                let object = with_table(&object, id, &table);
                self.apply(Op::ReplaceObject { object })?;
            }
        }
        self.put_charts(changed_charts)
    }

    /// Puts charts that follow their cells in their objects.
    fn put_charts(&mut self, charts: Vec<(NodeId, Chart)>) -> Result<(), ModelError> {
        for (id, chart) in charts {
            self.change_object(id, |object| {
                object.kind = ObjectKind::Chart(Arc::new(chart));
                Ok(())
            })?;
        }
        Ok(())
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use desk_model::chart::ChartKind;
use desk_model::table::Num;

use super::*;
use crate::editing::surfaces_test::on_every_surface;

/// The panel open on a chart of the editor, in a window.
struct Set {
    editor: TextEditor,
    panel: Rc<ChartDataPanel>,
    window: gtk::Window,
}

impl Set {
    fn new(editor: &TextEditor, kind: ChartKind) -> Self {
        editor.insert_chart(kind);
        let of = editor.clone();
        let panel = ChartDataPanel::new(Rc::new(move || Some(of.clone())));
        // As the window of a document does.
        let weak = Rc::downgrade(&panel);
        editor.connect_changed(move || {
            if let Some(panel) = weak.upgrade() {
                panel.follow();
            }
        });
        let weak = Rc::downgrade(&panel);
        editor.connect_selection_changed(move || {
            if let Some(panel) = weak.upgrade() {
                panel.follow();
            }
        });
        let window = gtk::Window::builder()
            .default_width(700)
            .default_height(260)
            .child(panel.widget())
            .build();
        window.present();
        panel.open();
        Self {
            editor: editor.clone(),
            panel,
            window,
        }
    }

    fn grid(&self) -> Grid {
        self.panel.grid.borrow().clone().unwrap()
    }

    fn chart(&self) -> Arc<Chart> {
        self.editor.selected_chart().unwrap()
    }

    /// What a cell of the panel shows.
    fn cell(&self, row: u32, col: u32) -> String {
        let Grid { editor, table } = self.grid();
        let table = editor.table_of(table).unwrap();
        let values = editor.table_values(&table);
        table.shown(&values, row, col, &editor.locale()).text
    }

    /// Types in a cell, as the keys do, and leaves it.
    fn write(&self, row: u32, col: u32, text: &str) {
        let Grid { editor, table } = self.grid();
        editor.select_cell(table, (row, col));
        editor.edit_cell(Some(text));
        editor.close_cell_editor(true);
        settle();
    }

    /// Runs a command of the menus on the cell chosen.
    fn run(&self, row: u32, col: u32, command: &str) {
        let Grid { editor, table } = self.grid();
        editor.select_cell(table, (row, col));
        self.panel.menu_of(&editor, None);
        self.panel.actions.activate_action(command, None);
        settle();
    }

    /// Whether a command of the menus is on in the menu of a cell.
    fn is_on(&self, row: u32, col: u32, command: &str) -> bool {
        let Grid { editor, table } = self.grid();
        editor.select_cell(table, (row, col));
        self.panel.menu_of(&editor, None);
        self.panel.actions.is_action_enabled(command)
    }

    /// The colors of the samples, and whether they are of the rows.
    fn samples(&self) -> (bool, Vec<Option<desk_model::Rgba>>) {
        let samples = self.grid().editor.samples().unwrap();
        (samples.rows, samples.colors.clone())
    }

    /// Whether the table is that of the data of the chart, with nothing more.
    fn agrees(&self) -> bool {
        let Grid { editor, table } = self.grid();
        let table = editor.table_of(table).unwrap();
        desk_model::chart_grid(&self.chart(), Some(&table)) == *table
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        self.window.destroy();
    }
}

/// Lets what waits for the loop run.
fn settle() {
    while glib::MainContext::default().iteration(false) {}
}

/// S131 AC-6, W142 AC-6.
#[test]
fn b217_s131_w142_ac6_a_cell_changes_the_chart_at_once() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let was = set.chart();
            assert_eq!(set.cell(0, 2), was.data.cols[1], "{surface}");
            assert_eq!(set.cell(2, 0), was.data.rows[1], "{surface}");
            assert!(set.agrees(), "{surface}");
            set.write(1, 1, "88");
            assert_eq!(set.chart().data.values[0][0], Some(Num(88.0)), "{surface}");
            set.write(0, 1, "First");
            assert_eq!(set.chart().data.cols[0], "First", "{surface}");
            assert_eq!(editor.undo_name().as_deref(), Some("Edit Chart Data"));
            // Undo is that of the document, and shows in the table.
            editor.undo();
            assert_eq!(set.cell(0, 1), was.data.cols[0], "{surface}");
            assert_eq!(set.cell(1, 1), "88", "{surface}");
            editor.undo();
            assert_eq!(set.chart(), was, "{surface}");
            assert!(set.agrees(), "{surface}");
            editor.redo();
            assert_eq!(set.cell(1, 1), "88", "{surface}");
        });
    });
}

/// S131 AC-2, W142 AC-2.
#[test]
fn b217_s131_w142_ac2_the_panel_follows_the_selected_chart() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let first = editor.selected_objects()[0];
            let open = || set.panel.widget().is_visible();
            assert!(open() && editor.selected_objects() == [first], "{surface}");
            // Another chart shows its own data, in columns of the usual width.
            let Grid {
                editor: grid,
                table,
            } = set.grid();
            grid.change_table("", |table, _| {
                table.set_width(1, 150_000);
            });
            settle();
            assert_eq!(grid.table_of(table).unwrap().width(1), 150_000);
            editor.insert_chart(ChartKind::Scatter);
            let second = editor.selected_objects()[0];
            assert!(open() && first != second && set.agrees(), "{surface}");
            assert_eq!(grid.table_of(table).unwrap().width(1), 64_000);
            assert_eq!(set.cell(1, 0), set.chart().data.rows[0], "{surface}");
            // What is typed is of the chart whose data were shown.
            editor.select_objects(vec![first]);
            grid.select_cell(table, (1, 1));
            grid.edit_cell(Some("5"));
            editor.select_objects(vec![second]);
            settle();
            assert!(set.agrees() && !grid.types_in_cell(), "{surface}");
            // A locked chart and no chart have none.
            editor.lock_objects(true);
            assert!(!open(), "{surface}");
            set.panel.open();
            assert!(!open(), "{surface}");
            editor.lock_objects(false);
            set.panel.open();
            assert!(open(), "{surface}");
            editor.select_objects(Vec::new());
            assert!(!open(), "{surface}");
            editor.select_objects(vec![first]);
            assert!(!open(), "{surface}");
            set.panel.open();
            set.panel.close();
            assert!(!open(), "{surface}");
        });
    });
}

#[test]
fn b217_ac2_closing_keeps_what_is_typed() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let Grid {
                editor: grid,
                table,
            } = set.grid();
            grid.select_cell(table, (2, 2));
            grid.edit_cell(Some("12"));
            set.panel.close();
            assert_eq!(set.chart().data.values[1][1], Some(Num(12.0)), "{surface}");
        });
    });
}

/// S131 AC-3, W142 AC-3; S131 AC-4, W142 AC-4;
/// S131 AC-5, W142 AC-5.
#[test]
fn b217_s131_w142_ac3_ac4_ac5_the_names_and_the_samples_of_the_series() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let Grid {
                editor: grid,
                table,
            } = set.grid();
            let shown = grid.table_of(table).unwrap();
            let data = &set.chart().data;
            assert_eq!((shown.header_rows(), shown.header_cols()), (1, 1));
            assert!(shown.options.freeze_rows && shown.options.freeze_columns);
            assert!(shown.style.texts.header_row.bold && shown.style.texts.header_column.bold);
            assert!(shown.rows() as usize > data.rows.len() + 20, "{surface}");
            assert!(shown.cols() as usize > data.cols.len() + 10, "{surface}");
            let color = |s| Some(set.chart().style(s).color());
            assert_eq!(set.samples(), (true, vec![color(0), color(1)]), "{surface}");
            // The other way round, as one step.
            assert_eq!(set.panel.series.active_name().as_deref(), Some("rows"));
            set.panel.series.set_active_name(Some("columns"));
            assert!(!set.chart().series_in_rows, "{surface}");
            let colors: Vec<_> = (0..data.cols.len()).map(color).collect();
            assert_eq!(set.samples(), (false, colors), "{surface}");
            editor.undo();
            assert!(set.chart().series_in_rows && set.samples().0, "{surface}");
            assert_eq!(set.panel.series.active_name().as_deref(), Some("rows"));
            // The x values and the sizes are no series of their own.
            editor.change_chart("Chart Type", |chart| {
                chart.set_kind(ChartKind::Bubble, "Size");
            });
            assert_eq!(set.samples().1, [None, color(1), None], "{surface}");
        });
    });
}

/// S131 AC-7, W142 AC-7; S131 AC-8, W142 AC-8.
#[test]
fn b217_s131_w142_ac7_ac8_what_a_cell_takes() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let was = set.chart();
            // A formula leaves its result, and a word nothing.
            set.write(1, 1, "=C2+D2");
            let sum = was.data.get(0, 1).unwrap() + was.data.get(0, 2).unwrap();
            assert_eq!(set.chart().data.get(0, 0), Some(sum), "{surface}");
            assert!(set.agrees(), "{surface}");
            set.write(1, 1, "word");
            assert_eq!(set.chart().data.values[0][0], None, "{surface}");
            assert!(set.agrees() && set.cell(1, 1).is_empty(), "{surface}");
            // After the data, a new series and a new category.
            let (rows, cols) = (was.data.rows.len(), was.data.cols.len());
            set.write(rows as u32 + 1, 0, "New");
            set.write(rows as u32 + 1, cols as u32 + 1, "7");
            let data = set.chart().data.clone();
            assert_eq!((data.rows.len(), data.cols.len()), (rows + 1, cols + 1));
            assert_eq!(
                data.rows.last().map(String::as_str),
                Some("New"),
                "{surface}"
            );
            assert_eq!(data.get(rows, cols), Some(7.0), "{surface}");
            assert_eq!(set.samples().1.len(), rows + 1, "{surface}");
            // Each was one step.
            for _ in 0..4 {
                editor.undo();
            }
            assert_eq!(set.chart(), was, "{surface}");
            assert!(set.agrees(), "{surface}");
        });
    });
}

/// S131 AC-9, W142 AC-9.
#[test]
fn b217_grf_03_s131_w142_ac9_cells_of_a_spreadsheet_are_pasted() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let Grid {
                editor: grid,
                table,
            } = set.grid();
            set.panel
                .root
                .clipboard()
                .set_text("\tNorth\tSouth\nOne\t1.5\t2\nTwo\t3\t4");
            grid.select_cell(table, (0, 0));
            grid.paste();
            for _ in 0..50 {
                settle();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let data = set.chart().data.clone();
            assert_eq!(data.cols[..2], ["North", "South"], "{surface}");
            assert_eq!(data.rows[..2], ["One", "Two"], "{surface}");
            assert_eq!((data.get(0, 0), data.get(1, 1)), (Some(1.5), Some(4.0)));
            assert!(set.agrees(), "{surface}");
        });
    });
}

/// S131 AC-10, W142 AC-10; S131 AC-11, W142 AC-11;
/// S131 AC-12, W142 AC-12.
#[test]
fn b217_grf_05_s131_w142_ac10_ac11_ac12_the_menus_of_the_table() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let set = Set::new(editor, ChartKind::Column);
            let was = set.chart();
            let look = was.style(1);
            set.run(2, 1, "row-above");
            let chart = set.chart();
            assert_eq!(chart.data.rows, [&was.data.rows[0], "", &was.data.rows[1]]);
            assert_eq!(chart.style(2), look, "{surface}");
            set.run(2, 1, "delete-row");
            assert_eq!(set.chart().data, was.data, "{surface}");
            assert_eq!(set.chart().style(1), look, "{surface}");
            set.run(2, 1, "column-after");
            assert_eq!(set.chart().data.cols[1], "", "{surface}");
            set.run(2, 2, "delete-column");
            assert_eq!(set.chart().data, was.data, "{surface}");
            // The names stay first.
            for (row, col, command, on) in [
                (0, 1, "row-above", false),
                (0, 1, "delete-row", false),
                (0, 1, "row-below", true),
                (1, 0, "column-before", false),
                (1, 0, "delete-column", false),
                (1, 0, "row-above", true),
                (1, 1, "column-before", true),
            ] {
                assert_eq!(set.is_on(row, col, command), on, "{surface}: {command}");
            }
            // Each menu has its commands.
            let grid = set.grid().editor;
            let commands = |bar| {
                let menu = set.panel.menu_of(&grid, bar);
                let sections = 0..menu.n_items();
                let sections = sections.filter_map(|n| menu.item_link(n, gio::MENU_LINK_SECTION));
                sections
                    .map(|section| section.n_items())
                    .collect::<Vec<_>>()
            };
            assert_eq!(commands(Some(crate::BarMenu::Row)), [2, 3, 1], "{surface}");
            assert_eq!(
                commands(Some(crate::BarMenu::Column)),
                [2, 3, 1],
                "{surface}"
            );
            assert_eq!(commands(None), [4, 2, 2], "{surface}");
        });
    });
}

/// S131 AC-1, W142 AC-1.
#[test]
fn b217_ps_0548_ac1_the_button_below_the_chart() {
    crate::with_gtk(|| {
        on_every_surface(|editor, surface| {
            let shown = || editor.chart_data_button_shown();
            assert!(!shown(), "{surface}");
            editor.insert_chart(ChartKind::Column);
            assert!(shown(), "{surface}");
            editor.lock_objects(true);
            assert!(!shown(), "{surface}");
            editor.lock_objects(false);
            assert!(shown(), "{surface}");
            editor.select_objects(Vec::new());
            assert!(!shown(), "{surface}");
        });
    });
}

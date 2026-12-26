// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Desk Tables, the spreadsheet app of Desk.
//!
//! Desk Tables aims at feature parity and document compatibility with
//! Numbers '09, and saves documents as ODF spreadsheets.

mod area;
mod bars;
mod inspector;
mod menus;
mod view;

use std::path::Path;

use desk_filters::files::{self, Format};
use desk_ui::commands::{Command, Needs, Section, When};
use desk_ui::gtk::glib;
use desk_ui::i18n::{n_, tr};
use desk_ui::{
    AppInfo, CellsMenu, ContainerKind, Document, Level, Look, OpenError, Opened, Opener, Profile,
    Protection, Setting, StartTemplate, TemplateFormat, TemplateSection,
};

const APP: AppInfo = AppInfo {
    id: "br.com.brahm.Desk.Tables",
    name: "Desk Tables",
    version: env!("CARGO_PKG_VERSION"),
    metainfo: None,
};

/// The commands that only Desk Tables has, with the keys decided for
/// interface B on 2026-11-14: Alt and the arrows add rows and columns,
/// Ctrl+Shift+F shows the formula list, and Ctrl+Shift+T the table styles.
/// Ctrl+PageUp and Ctrl+PageDown switch the document tabs, as in GNOME,
/// so the sheets take Alt (D-023).
const COMMANDS: &[Command] = &[
    Command::run(
        "win.formula-list",
        n_("Show the formula list"),
        &["<Control><Shift>f"],
        Section::Panes,
        Needs::Nothing,
    )
    .label(n_("Formula _List")),
    Command::run(
        "win.table-styles",
        n_("Show the table styles in the sidebar"),
        &["<Control><Shift>t"],
        Section::Panes,
        Needs::Nothing,
    )
    .label(n_("_Table Styles")),
    Command::keys(
        n_("Delete the table selected"),
        &["Delete"],
        Section::Objects,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Select the table, then nothing"),
        &["Escape"],
        Section::Objects,
        Needs::Nothing,
    ),
    Command::run(
        "win.previous-sheet",
        n_("Previous sheet"),
        &["<Alt>Page_Up"],
        Section::Container,
        Needs::Nothing,
    )
    .label(n_("_Previous Sheet")),
    Command::run(
        "win.next-sheet",
        n_("Next sheet"),
        &["<Alt>Page_Down"],
        Section::Container,
        Needs::Nothing,
    )
    .label(n_("_Next Sheet")),
    Command::keys(
        n_("Move to another cell"),
        &["Left", "Right", "Up", "Down"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Next or previous cell in the row"),
        &["Tab", "<Shift>Tab"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Next cell in the column"),
        &["Return"],
        Section::Container,
        Needs::Nothing,
    ),
    Command::keys(
        n_("Select cells"),
        &["<Shift>Left", "<Shift>Right", "<Shift>Up", "<Shift>Down"],
        Section::Container,
        Needs::Nothing,
    ),
    // The commands of the menus with no key.
    // The item after Paste in the menu of cells, as mockup tables/66
    // draws it (B-249).
    Command::menu("win.paste-formula-results", n_("Paste _Formula Results")),
    Command::menu(
        "win.show-highlighting-rules",
        n_("Show _Highlighting Rules…"),
    )
    .when(When::Table),
    // What the menus of the bars of a table have with a later phase, as
    // mockups tables/517 to 519 draw them: off until then (D-094).
    Command::menu("win.table-hide-row", n_("Hide Ro_w")),
    Command::menu("win.table-hide-column", n_("_Hide Column")),
    Command::menu("win.table-unhide-rows", n_("Unhide All Ro_ws")),
    Command::menu("win.table-unhide-columns", n_("Un_hide All Columns")),
    // The kinds of table with checkboxes, which only a spreadsheet answers
    // (T051, AC-24).
    Command::menu("win.insert-table-kind('checklist')", n_("Checklist")),
    Command::menu(
        "win.insert-table-kind('sums-checklist')",
        n_("Checklist With Sums"),
    ),
    Command::menu("win.table-freeze-rows", n_("Free_ze Header Rows")).when(When::HeaderRows),
    Command::menu("win.table-freeze-columns", n_("Freeze Header Col_umns"))
        .when(When::HeaderColumns),
    Command::menu("win.table-sort-options", n_("Show Sort _Options")),
    Command::menu("win.table-quick-filter", n_("_Quick Filter…")),
    Command::menu("win.table-filter-options", n_("Show Filter Opt_ions")),
    Command::menu("win.table-add-category", n_("Add Cate_gory")),
    Command::menu("win.table-category-options", n_("Show Categor_y Options")),
    Command::menu("win.table-group-row", n_("Create _Group for Row")),
    Command::menu("win.table-pivot", n_("Create Pi_vot Table")),
    // TODO(B-237): the exports of T5.
    Command::menu("win.export-excel", n_("_Excel…")),
    Command::menu("win.export-csv", n_("_CSV…")),
    Command::menu("win.sheets", n_("Tables and Charts")),
    Command::menu("win.formula-bar", n_("For_mula Bar")),
    // Only Numbers has it. Its key, Ctrl+=, is the zoom of GNOME (D-233).
    Command::menu("win.edit-cell-as-formula", n_("Edit Cell as Formula")).when(When::OneCell),
    Command::menu("win.go-to-cell", n_("Go to _Cell…")),
    Command::menu("win.go-to-table", n_("Go to Table")),
    Command::menu("win.add-sheet", n_("_Sheet")),
    Command::menu("win.duplicate-sheet", n_("_Duplicate Sheet")),
    Command::menu("win.rename-sheet", n_("Re_name…")),
    Command::menu("win.move-sheet('up')", n_("Move _Left")),
    Command::menu("win.move-sheet('down')", n_("Move _Right")),
    Command::menu("win.delete-sheet", n_("_Delete")),
    Command::menu("win.move-item('up')", n_("Move _Up")),
    Command::menu("win.move-item('down')", n_("Move Do_wn")),
    Command::menu(
        "win.move-item('previous-sheet')",
        n_("Move to the _Previous Sheet"),
    ),
    Command::menu("win.move-item('next-sheet')", n_("Move to the _Next Sheet")),
    Command::menu("win.delete-item", n_("_Delete")),
    // The commands of an action with a parameter, whose values name the
    // items of the menus.
    Command::menu("cell.function", n_("_Function")),
];

/// The files of Desk Tables: OpenDocument spreadsheets (SF-13).
const OPENER: Opener = Opener {
    filters: &[(n_("OpenDocument Spreadsheet"), &["ods", "ots"])],
    open,
    saves: (n_("OpenDocument Spreadsheet"), "ods"),
    save,
    objects: None,
    word: None,
    epub: None,
    template: Some(TemplateFormat {
        name: n_("OpenDocument Spreadsheet Template"),
        extension: "ots",
        media_type: desk_filters::SPREADSHEET_TEMPLATE_TYPE,
        save: save_template,
        thumbnail: desk_filters::thumbnail_at,
        title: n_("Choose a Template"),
        about: n_("Start a new spreadsheet, or open an OpenDocument spreadsheet."),
        // TODO(B-253): the template Table and Chart.
        sections: &[TemplateSection {
            title: n_("Basic"),
            templates: &[StartTemplate {
                target: "blank",
                name: n_("Blank"),
                look: Look::Table,
            }],
        }],
        start: |_| {
            desk_ui::with_ready_styles(Document::new_spreadsheet(&tr("Sheet"), &tr("Table")))
        },
    }),
};

/// Reads an OpenDocument spreadsheet. The sheets and the tables of a file
/// of another program get the names a new spreadsheet gives.
fn open(path: &Path, password: Option<&str>) -> Result<Opened, OpenError> {
    match Format::of(path) {
        Some(format @ (Format::Ods | Format::Ots)) => {
            files::read(path, format, password, (&tr("Sheet"), &tr("Table")))
        }
        _ => Err(OpenError::Failed(tr(
            "Desk Tables opens OpenDocument spreadsheets (.ods).",
        ))),
    }
}

/// Writes a spreadsheet as an OpenDocument spreadsheet, with its preview,
/// or encrypted with its password and no preview (W026).
fn save(
    document: &Document,
    thumbnail: Option<&[u8]>,
    protection: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    files::write(document, Format::Ods, thumbnail, protection)
}

/// Writes a spreadsheet as an OpenDocument spreadsheet template, as
/// [`save`] writes a spreadsheet (T020, DOC-13).
fn save_template(
    document: &Document,
    thumbnail: Option<&[u8]>,
    protection: Option<&Protection>,
) -> Result<Vec<u8>, String> {
    files::write(document, Format::Ots, thumbnail, protection)
}

/// What the shared window reads to be the window of Desk Tables.
static PROFILE: Profile = Profile {
    info: APP,
    container: ContainerKind::Sheets,
    files: Some(&OPENER),
    guide: false,
    commands: COMMANDS,
    levels: &[Level::Format, Level::Data, Level::Sheet],
    area: Some(area::SheetsArea::in_tab),
    settings: &[
        Setting::NewSpreadsheets,
        Setting::HeaderNamesAsLabels,
        Setting::CellSuggestions,
    ],
    exports: &["win.export-pdf", "win.export-excel", "win.export-csv"],
    cells: CellsMenu {
        paste: "win.paste-formula-results",
        highlighting: true,
    },
};

fn main() -> glib::ExitCode {
    desk_ui::run(&PROFILE)
}

#[cfg(test)]
mod tests {
    use desk_ui::gtk::gio;

    /// B-307: Undo, Redo and the file keep what actions at random do.
    #[test]
    fn b307_actions_at_random_are_undone_redone_and_saved() {
        let path = std::env::temp_dir().join(format!("desk-b307-{}.ods", std::process::id()));
        let reopen = |document: &desk_ui::Document| {
            std::fs::write(&path, super::save(document, None, None).unwrap()).unwrap();
            super::open(&path, None).unwrap().document
        };
        desk_ui::act_at_random(
            |_| desk_ui::Document::new_spreadsheet("Sheet", "Table"),
            reopen,
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn app_id_is_valid() {
        assert!(gio::Application::id_is_valid(super::APP.id));
    }

    #[test]
    fn int_23_the_profile_has_a_guide_when_one_is_installed_under_its_id() {
        // F1 and Help open the guide that ci/update-help.sh installs under
        // the id of the app (INT-23, D-016, B-165 AC-1).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let script = std::fs::read_to_string(root.join("ci/update-help.sh")).unwrap();
        let installed = script.contains(&format!("app={}\n", super::APP.id));
        assert_eq!(super::PROFILE.guide, installed);
    }

    #[test]
    fn ngnm_11_the_register_of_the_app_has_one_command_for_each_key() {
        // Each action once, each key one that GTK knows, and no two
        // commands of the app with one key; a key of the app takes the key
        // of a shared command (B-168 AC-2, AC-5).
        assert_eq!(
            desk_ui::commands::problems(&super::PROFILE),
            Vec::<String>::new()
        );
    }

    #[test]
    fn nint_07_the_shortcuts_decided_for_tables_are_set() {
        let keys = |action: &str| {
            super::PROFILE
                .command(action)
                .map(|c| c.keys.to_vec())
                .unwrap_or_default()
        };
        // Decided on 2026-11-14 and approved again on 2026-11-15. The keys
        // the shared window sets, Ctrl+/ for the command search, F9 for the
        // sidebar, Ctrl+Alt+I for the Inspector and Ctrl+Alt+F for the
        // search results, are pressed by tests/ui/tables.py (B-165 AC-11).
        assert_eq!(keys("win.formula-list"), ["<Control><Shift>f"]);
        assert_eq!(keys("win.table-styles"), ["<Control><Shift>t"]);
        assert_eq!(keys("win.table-add-row-above"), ["<Alt>Up"]);
        assert_eq!(keys("win.table-add-row-below"), ["<Alt>Down"]);
        assert_eq!(keys("win.table-add-column-before"), ["<Alt>Left"]);
        assert_eq!(keys("win.table-add-column-after"), ["<Alt>Right"]);
    }

    #[test]
    fn app_has_its_icons() {
        assert!(desk_ui::has_icon(super::APP.id));
        assert!(desk_ui::has_icon(&format!("{}-symbolic", super::APP.id)));
    }
}

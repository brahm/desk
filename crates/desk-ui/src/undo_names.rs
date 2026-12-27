// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The names of the changes that Undo and Redo take back and bring back,
//! as Pages shows them in its menus: "Undo Typing", "Redo Paste" (DOC-12).

use crate::i18n::{n_, tr, trc};

/// The name of a change to the number of columns of a table, which some
/// languages name otherwise than the columns of a page: the key of
/// `trc("table", "Columns")`, which the Table pane names its field with
/// and which is extracted there.
pub const TABLE_COLUMNS: &str = "table\u{4}Columns";

/// The changes with a name to show, marked for translation. A change
/// whose name is not here shows as plain Undo or Redo, so that a name is
/// never shown in another language than the menu.
const NAMES: &[&str] = &[
    n_("Add"),
    n_("Add Column"),
    n_("Add Linked Text Box"),
    n_("Add Row"),
    n_("Add to Thread"),
    n_("Background"),
    n_("Bookmark Suggestions"),
    n_("Breaks"),
    n_("Capitalize"),
    n_("Change Document Info"),
    n_("Change Language and Region"),
    n_("Change Value"),
    n_("Character Style"),
    n_("Columns"),
    TABLE_COLUMNS,
    n_("Convert Quotes"),
    n_("Create New Thread"),
    n_("3D Scene"),
    n_("Chart Font"),
    n_("Chart Style"),
    n_("Create Chart Style"),
    n_("Create Table Style"),
    n_("Data Format"),
    n_("Data Set"),
    n_("Gaps"),
    n_("Interactive Chart"),
    n_("Radar Chart"),
    n_("Chart Colors"),
    n_("Chart Type"),
    n_("Inner Radius"),
    n_("Legend"),
    n_("Share X Values"),
    n_("Title"),
    n_("Leader Lines"),
    n_("Wedge Position"),
    n_("Show Series As"),
    n_("Plot On"),
    n_("Bubble Data"),
    n_("Summary Labels"),
    n_("Data Symbol"),
    n_("Connection Lines"),
    n_("Trendline"),
    n_("Error Bars"),
    n_("Rounded Corners"),
    n_("Reference Line"),
    n_("Description"),
    n_("Optimize Media"),
    n_("Delete"),
    n_("Delete Column"),
    n_("Delete Row"),
    n_("Delete Style"),
    n_("Stop Skipping Slide"),
    n_("Draw Shape"),
    n_("Layout Order"),
    n_("Outline Table Title"),
    n_("Move Cells"),
    n_("Move Column"),
    n_("Move Row"),
    n_("Copy Cells"),
    n_("Insert Copied Rows"),
    n_("Insert Copied Columns"),
    n_("Create Custom Format"),
    n_("Edit Custom Format"),
    n_("Move Custom Format"),
    n_("Delete Custom Format"),
    n_("Paste Chart Style"),
    n_("Paste Table Style"),
    n_("Remove from Thread"),
    n_("Start Thread"),
    n_("Table of Contents Range"),
    n_("Table Style"),
    n_("Table Title"),
    n_("Drop Cap"),
    n_("Drop Cap Style"),
    n_("Duplicate"),
    n_("Capture Pages"),
    n_("Insert Pages"),
    n_("Delete Captured Pages"),
    n_("Move with Text"),
    n_("Stay on Page"),
    n_("Add Page"),
    n_("Change Page Template"),
    n_("Reapply Page Template"),
    n_("Reapply Table Style to Selection"),
    n_("Create Page Template"),
    n_("Delete Page Template"),
    n_("Define as Placeholder"),
    n_("Remove Placeholder"),
    n_("Placeholder Tag"),
    n_("Edit Chart Data"),
    n_("Edit Note"),
    n_("Edit Presenter Notes"),
    n_("Edit Text"),
    n_("Edit Text Box"),
    n_("Field"),
    n_("Fill"),
    // The guides fixed on the pages (OBJ-28).
    n_("Add Guide"),
    n_("Move Guide"),
    n_("Remove Guide"),
    n_("Clear All Guides"),
    n_("Paste Guides"),
    n_("Header"),
    n_("Hyphenation"),
    n_("Import Styles"),
    n_("Insert Break"),
    n_("Insert Chart"),
    n_("Insert Connection Line"),
    n_("Change Line Type"),
    n_("Offset"),
    n_("Insert Field"),
    n_("Insert Image"),
    // The drawings of Pages 15.4 (W117).
    n_("Draw"),
    n_("Erase"),
    n_("Animate Drawing"),
    // The image gallery of Pages 15.4 (W111).
    n_("Insert Image Gallery"),
    n_("Insert 3D Object"),
    n_("Rotate 3D Object"),
    n_("Reset Rotation"),
    n_("Add Images"),
    n_("Show Image"),
    n_("Move Image"),
    n_("Place Image"),
    n_("Remove Image"),
    n_("Remove Images"),
    n_("Remove Phonetic Guide"),
    n_("Image Description"),
    n_("Caption for Each Image"),
    // Combining shapes, as in Pages 15.4 (W113).
    n_("Unite"),
    n_("Intersect"),
    n_("Subtract"),
    n_("Exclude"),
    n_("Break Apart"),
    n_("Insert Link"),
    n_("Insert Note"),
    n_("Insert Shape"),
    n_("Insert Table"),
    n_("Insert Formula"),
    n_("Insert Table of Contents"),
    n_("Insert Text Box"),
    n_("Instant Alpha"),
    n_("Language"),
    n_("Ligatures"),
    n_("Links"),
    n_("List"),
    n_("List Level"),
    n_("List Start"),
    n_("List Style"),
    n_("Tiered Numbers"),
    n_("Make Lower Case"),
    n_("Make Upper Case"),
    n_("Merge Cells"),
    n_("Convert Table to Text"),
    n_("Convert Text to Table"),
    n_("Split Cell"),
    n_("Move"),
    n_("Move Topic"),
    n_("New Style"),
    n_("Note"),
    n_("Notes"),
    n_("Nudge"),
    n_("Outline Level"),
    n_("Paragraph Style"),
    n_("Paste"),
    n_("Paste Style"),
    n_("Populate With"),
    n_("Redefine Style"),
    n_("Rename Style"),
    n_("Replace"),
    n_("Replace All"),
    n_("Replace File"),
    n_("Replace Font"),
    n_("Replace Style"),
    n_("Clear Override"),
    n_("Set as Default Text Box Appearance"),
    n_("Shape"),
    n_("Skip Slide"),
    n_("Sort"),
    n_("Style Shortcut"),
    n_("Styles"),
    n_("Substitute Closest Match"),
    n_("Text"),
    n_("Typing"),
    n_("Unmerge Cells"),
    n_("Add Sheet"),
    n_("Change Table"),
    n_("Delete Sheet"),
    n_("Duplicate Sheet"),
    n_("Move Sheet"),
    n_("Rename Sheet"),
    n_("Rename Table"),
    n_("Add Comment"),
    n_("Edit Comment"),
    n_("Delete Comment"),
    n_("Add Reply"),
    n_("Edit Reply"),
    n_("Move Comment"),
    n_("Resize Comment"),
    n_("Delete Reply"),
    // The tracking of changes (W148, REV-03, REV-06).
    n_("Track Changes"),
    n_("Pause Tracking"),
    n_("Phonetic Guide"),
    n_("Turn Off Tracking"),
    n_("Accept Change"),
    n_("Reverse Column Order"),
    n_("Reject Change"),
    n_("Accept Changes"),
    n_("Reject Changes"),
    n_("Accept All Changes"),
    n_("Reject All Changes"),
    // Formatting, objects, fields and the rest of the window (DOC-12).
    n_("Adjust Image"),
    n_("Auto Levels"),
    n_("Alignment"),
    n_("Author Color"),
    n_("Auto Page Numbers"),
    n_("Baseline"),
    n_("Baseline Shift"),
    n_("Borders"),
    n_("Pagination and Breaks"),
    n_("Capitalization"),
    n_("Character Background"),
    n_("Character Spacing"),
    n_("Clear"),
    n_("Column Width"),
    n_("Row Height"),
    n_("Table Size"),
    n_("Comment"),
    n_("Cut"),
    n_("Distribute"),
    n_("Edit Mask"),
    n_("Edit Page Templates"),
    n_("Emphasis Marks"),
    n_("Enhance"),
    n_("Facing Pages"),
    n_("Field Format"),
    n_("Font Size"),
    n_("Alternating Row Color"),
    n_("Table Font Size"),
    n_("Table Outline"),
    n_("Gridlines"),
    n_("Axis Line"),
    n_("Axis Name"),
    n_("Axis Scale"),
    n_("Category Labels"),
    n_("Label Angle"),
    n_("Radial Lines"),
    n_("Series Names"),
    n_("Tick Marks"),
    n_("Value Labels"),
    n_("Freeze Header Rows"),
    n_("Freeze Header Columns"),
    n_("Header and Footer"),
    n_("Headers and Footers"),
    n_("Insert Bookmark"),
    n_("Insert Equation"),
    n_("Inset"),
    n_("Layout"),
    n_("Line Spacing"),
    n_("Link"),
    n_("Mail Merge Source"),
    n_("Make Characters Full Width"),
    n_("Make Characters Half Width"),
    n_("Make Editable"),
    n_("Make Sharp Point"),
    n_("Make Smooth Point"),
    n_("Make Bézier Point"),
    n_("Join"),
    n_("Divide Path"),
    n_("Close Path"),
    n_("Mask with Shape"),
    n_("Media"),
    n_("Merge Contact"),
    n_("Move to Page"),
    n_("Move to Section Master"),
    n_("Note Mark"),
    n_("Note Text"),
    n_("Opacity"),
    n_("Outline"),
    n_("Page Setup"),
    n_("Paragraph Background"),
    n_("Poster Frame"),
    n_("Volume"),
    n_("Reduce File Size"),
    n_("Reduce Media"),
    n_("Edit Recording"),
    n_("Reflection"),
    n_("Reset Image"),
    n_("Reset Mask"),
    n_("Restore Colors"),
    n_("Section"),
    n_("Shadow"),
    n_("Stroke"),
    n_("Table of Contents"),
    n_("Text Color"),
    n_("Text Shadow"),
    n_("Text Wrap"),
    n_("Typeface"),
    n_("Typography"),
    n_("Update Fields"),
    n_("Update Table of Contents"),
    n_("Vertical Alignment"),
    n_("Vertical Text"),
    n_("Wrap Text"),
    // Objects, lists, pages and sections (DOC-12).
    n_("3D"),
    n_("Align"),
    n_("Bullet"),
    n_("Conditional Highlighting"),
    n_("Convert Formula to Text"),
    n_("Convert to Page Layout"),
    n_("Copy Pages"),
    n_("Copy Sections"),
    n_("Define Default Style"),
    n_("Delete Page"),
    n_("Document Body"),
    n_("Edit Equation"),
    n_("Edit Points"),
    n_("Group"),
    n_("Image Bullet"),
    n_("Indent"),
    n_("Insert Page"),
    n_("Label Color"),
    n_("Label Position"),
    n_("Label Size"),
    n_("Move Pages"),
    n_("Move Sections"),
    n_("Number Format"),
    n_("Object Style"),
    n_("Original Size"),
    n_("Paste Pages"),
    n_("Paste Sections"),
    n_("Reapply Defaults"),
    n_("Reset Text and Object Handles"),
    n_("Rotate"),
    n_("Text Direction"),
    n_("Title Position"),
    n_("Ungroup"),
    n_("Update Style"),
];

/// The name of a change in the language of the interface, if it has one
/// to show. The name may have been kept translated already.
fn shown(name: &str) -> Option<String> {
    NAMES
        .iter()
        .find(|known| **known == name || translated(known) == name)
        .map(|known| translated(known))
}

/// A name in the language of the interface, with its context, if it has
/// one, before a U+0004 as in the catalogs.
fn translated(name: &str) -> String {
    match name.split_once('\u{4}') {
        Some((context, message)) => trc(context, message),
        None => tr(name),
    }
}

/// A label of the form `format`, with the name of a change in place of
/// `{action}`. In English the name keeps its capitals ("Undo Typing"); a
/// translation follows the capitalization of GNOME in its language, with
/// only the first word capitalized ("Desfazer digitação"), unless it puts
/// `{Action}` for a name that keeps its capital, as German nouns do
/// ("Rückgängig: Tippen").
fn label(format: &str, name: &str) -> String {
    fill(&tr(format), format, name)
}

/// The label of `label`, from the translation of `format`.
fn fill(translated: &str, format: &str, name: &str) -> String {
    if translated.contains("{Action}") {
        return translated.replace("{Action}", name);
    }
    let name = if translated == format {
        name.to_owned()
    } else {
        let mut chars = name.chars();
        chars
            .next()
            .map(|first| first.to_lowercase().chain(chars).collect())
            .unwrap_or_default()
    };
    translated.replace("{action}", &name)
}

/// The label of Undo for the change it takes back.
pub fn undo_label(name: Option<&str>) -> String {
    match name.and_then(shown) {
        // Translators: {action} is the name of the change, with its first
        // letter made small; write {Action} instead to keep its capital,
        // as German nouns do.
        Some(name) => label(n_("_Undo {action}"), &name),
        None => tr("_Undo"),
    }
}

/// The label of Redo for the change it brings back.
pub fn redo_label(name: Option<&str>) -> String {
    match name.and_then(shown) {
        // Translators: as for "_Undo {action}".
        Some(name) => label(n_("_Redo {action}"), &name),
        None => tr("_Redo"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_12_undo_and_redo_name_the_change() {
        assert_eq!(undo_label(Some("Typing")), "_Undo Typing");
        assert_eq!(redo_label(Some("Paste")), "_Redo Paste");
        assert_eq!(undo_label(Some("Insert Bookmark")), "_Undo Insert Bookmark");
        // A change without a name to show, or none at all.
        assert_eq!(undo_label(Some("Nudge 7")), "_Undo");
        assert_eq!(redo_label(None), "_Redo");
        // A name with a context shows without it.
        assert_eq!(undo_label(Some(TABLE_COLUMNS)), "_Undo Columns");
        // In Lithuanian, the columns of a table and of a page apart, also
        // for a name kept translated already.
        crate::i18n::in_language(Some("lt"), || {
            let table = undo_label(Some(TABLE_COLUMNS));
            assert!(table.contains("stulpeliai"), "{table}");
            assert_eq!(undo_label(Some(&tr(TABLE_COLUMNS))), table);
            let page = undo_label(Some("Columns"));
            assert!(page.contains("skiltys"), "{page}");
        });
    }

    #[test]
    fn doc_12_a_translation_lowers_the_name_unless_it_keeps_the_capital() {
        let format = "_Undo {action}";
        assert_eq!(
            fill("_Desfazer {action}", format, "Digitação"),
            "_Desfazer digitação"
        );
        assert_eq!(
            fill("Rück_gängig: {Action}", format, "Tippen"),
            "Rück_gängig: Tippen"
        );
        assert_eq!(fill(format, format, "Typing"), "_Undo Typing");
    }
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls over the document of window M+, in place of the bottom
//! bar of interface B (GNM-13, step 3 of M+): the zoom between Zoom Out
//! and Zoom In over the end corner (INT-07), and over the foot the count
//! of the document, or of the selection when text is selected (DOC-20).
//! Go to Page and Navigate By, which the bar had in the menu of its
//! position, are in the View menu (INT-19); the arrows of the bar went
//! with it, and their keys stay.

use adw::prelude::*;
use desk_model::Statistics;
use gtk::gio;

use crate::editing::Navigate;
use crate::geometry;
use crate::i18n::{tr, trc, trn};

/// What the count at the end of the bar counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Words,
    Characters,
    CharactersWithoutSpaces,
    Paragraphs,
    Pages,
}

impl Count {
    /// Every kind, in the order of the menu.
    pub const ALL: [Self; 5] = [
        Self::CharactersWithoutSpaces,
        Self::Characters,
        Self::Words,
        Self::Paragraphs,
        Self::Pages,
    ];

    /// The name of the kind in the state of the action and in the
    /// preferences.
    pub fn name(self) -> &'static str {
        match self {
            Self::Words => "words",
            Self::Characters => "characters",
            Self::CharactersWithoutSpaces => "characters-without-spaces",
            Self::Paragraphs => "paragraphs",
            Self::Pages => "pages",
        }
    }

    /// The kind with a name, or words.
    pub fn from_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|k| k.name() == name)
            .unwrap_or(Self::Words)
    }

    /// The item of the menu that chooses it.
    fn menu_label(self) -> String {
        match self {
            Self::Words => tr("_Words"),
            Self::Characters => tr("_Characters"),
            Self::CharactersWithoutSpaces => tr("Characters _Without Spaces"),
            Self::Paragraphs => tr("_Paragraphs"),
            Self::Pages => tr("Pa_ges"),
        }
    }

    /// How many of the kind some text has.
    fn of(self, statistics: &Statistics) -> usize {
        match self {
            Self::Words => statistics.words,
            Self::Characters => statistics.characters,
            Self::CharactersWithoutSpaces => statistics.characters_without_spaces,
            Self::Paragraphs => statistics.paragraphs,
            Self::Pages => 0,
        }
    }
}

/// A number with its thousands apart, as 26,171 or, in Portuguese,
/// 26.171.
pub fn grouped(n: usize) -> String {
    group_digits(
        n,
        &trc("thousands separator", ","),
        crate::i18n::interface_groups_by_lakh(),
    )
}

/// The digits of `n` in groups of three, or, by `lakh`, a group of three
/// and then groups of two, as Hindi writes them: 12,34,567.
fn group_digits(n: usize, separator: &str, lakh: bool) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        // How many digits are left after this one.
        let left = digits.len() - i;
        let breaks = if lakh {
            left >= 3 && (left == 3 || (left - 3).is_multiple_of(2))
        } else {
            left.is_multiple_of(3)
        };
        if i > 0 && breaks {
            out.push_str(separator);
        }
        out.push(digit);
    }
    out
}

/// The count at the end of the bar: of the document, or of the text
/// selected when there is some, with no total, as Pages 15.4 shows it
/// ("3 words"). Pages are always those of the document.
pub fn count_label(
    kind: Count,
    all: &Statistics,
    selected: Option<&Statistics>,
    pages: usize,
) -> String {
    let n = match (kind, selected) {
        (Count::Pages, _) => pages,
        (_, Some(selected)) => kind.of(selected),
        (_, None) => kind.of(all),
    };
    plural_of(kind, n).replace("{n}", &grouped(n))
}

/// The plural form of the count, with `{n}` for the number.
fn plural_of(kind: Count, n: usize) -> String {
    let n = n as u64;
    match kind {
        Count::Words => trn("{n} word", "{n} words", n),
        Count::Characters => trn("{n} character", "{n} characters", n),
        Count::CharactersWithoutSpaces => trn(
            "{n} character without spaces",
            "{n} characters without spaces",
            n,
        ),
        Count::Paragraphs => trn("{n} paragraph", "{n} paragraphs", n),
        Count::Pages => trn("{n} page", "{n} pages", n),
    }
}

/// The name of a kind of place, in the Navigate By menu.
fn navigate_label(kind: Navigate) -> String {
    match kind {
        Navigate::Page => tr("Page"),
        Navigate::Section => tr("Section"),
        Navigate::Note => tr("Note"),
        Navigate::Comment => tr("Comment"),
        Navigate::Link => tr("Link"),
        Navigate::Bookmark => tr("Bookmark"),
        Navigate::Style => tr("Paragraph Style"),
    }
}

/// Fills the items that go to the previous and the next place, named
/// after where they go.
pub(crate) fn fill_steps(steps: &gio::Menu, slides: bool, kind: Navigate) {
    let (previous, next) = if slides {
        (tr("_Previous Slide"), tr("_Next Slide"))
    } else {
        step_labels(kind)
    };
    steps.remove_all();
    steps.append(Some(&previous), Some("win.navigate(false)"));
    steps.append(Some(&next), Some("win.navigate(true)"));
}

/// The items of the View menu that go to the previous and the next place
/// of a kind.
fn step_labels(kind: Navigate) -> (String, String) {
    match kind {
        Navigate::Page => (tr("_Previous Page"), tr("_Next Page")),
        Navigate::Section => (tr("_Previous Section"), tr("_Next Section")),
        Navigate::Note => (tr("_Previous Note"), tr("_Next Note")),
        Navigate::Comment => (tr("_Previous Comment"), tr("_Next Comment")),
        Navigate::Link => (tr("_Previous Link"), tr("_Next Link")),
        Navigate::Bookmark => (tr("_Previous Bookmark"), tr("_Next Bookmark")),
        Navigate::Style => (
            tr("_Previous Paragraph of the Style"),
            tr("_Next Paragraph of the Style"),
        ),
    }
}

/// The navigation section of the View menu (INT-19, KINT-11): Go to Page,
/// a field held by the item `go-to-page`, the previous and the next place,
/// the first and the last page, and Navigate By; in Desk Slides Go to Slide, the previous and the next
/// slide, and the first and the last.
pub(crate) fn navigation_menu(slides: bool, steps: &gio::Menu) -> gio::Menu {
    let menu = gio::Menu::new();
    let go = gio::Menu::new();
    let item = gio::MenuItem::new(None, None);
    item.set_attribute_value("custom", Some(&"go-to-page".to_variant()));
    go.append_item(&item);
    menu.append_section(None, &go);
    menu.append_section(None, steps);
    if slides {
        let ends = gio::Menu::new();
        ends.append(Some(&tr("_First Slide")), Some("win.go-to-slide('first')"));
        ends.append(Some(&tr("_Last Slide")), Some("win.go-to-slide('last')"));
        menu.append_section(None, &ends);
        return menu;
    }
    // First Page and Last Page, as the Go To menu of Pages 15.4 has them
    // (B-028).
    let ends = gio::Menu::new();
    ends.append(
        Some(&tr("_First Page")),
        Some("win.go-to-page-end('first')"),
    );
    ends.append(Some(&tr("_Last Page")), Some("win.go-to-page-end('last')"));
    menu.append_section(None, &ends);
    let by = gio::Menu::new();
    for kind in Navigate::ALL {
        let item = gio::MenuItem::new(Some(&navigate_label(kind)), None);
        item.set_action_and_target_value(Some("win.navigate-by"), Some(&kind.name().to_variant()));
        by.append_item(&item);
    }
    let submenu = gio::Menu::new();
    submenu.append_submenu(Some(&tr("Navigate _By")), &by);
    menu.append_section(None, &submenu);
    menu
}

/// The menu of the count: what it counts, and Show Statistics (DOC-20).
pub(crate) fn count_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let kinds = gio::Menu::new();
    for kind in Count::ALL {
        let item = gio::MenuItem::new(Some(&kind.menu_label()), None);
        item.set_action_and_target_value(Some("win.count"), Some(&kind.name().to_variant()));
        kinds.append_item(&item);
    }
    menu.append_section(None, &kinds);
    let statistics = gio::Menu::new();
    statistics.append(Some(&tr("Show _Statistics")), Some("win.statistics"));
    menu.append_section(None, &statistics);
    menu
}

/// The zoom menu of a container, at the bottom and in the View menu
/// (INT-07, NINT-04), with Zoom to Selection; for slides also Zoom to Fit
/// Content and Auto-Center, as Keynote 15.4 has them (B-027). A sheet
/// has no page to fit.
pub fn zoom_menu(container: crate::ContainerKind) -> gio::Menu {
    use crate::ContainerKind::{Pages, Sheets, Slides};
    let slides = container == Slides;
    let menu = gio::Menu::new();
    let levels = gio::Menu::new();
    for level in geometry::ZOOM_LEVELS {
        let item = gio::MenuItem::new(Some(&geometry::zoom_label(level)), None);
        item.set_action_and_target_value(Some("win.zoom"), Some(&level.to_string().to_variant()));
        levels.append_item(&item);
    }
    menu.append_section(None, &levels);
    // A slide is seen whole: it fits the view, where a page fits its
    // width or its height (B-165, AC-11).
    let fits = match container {
        Slides => vec![(tr("_Fit Slide"), "fit-page")],
        Pages => vec![
            (tr("Fit _Width"), "fit-width"),
            (tr("Fit _Page"), "fit-page"),
        ],
        Sheets => Vec::new(),
    };
    if !fits.is_empty() {
        let fit = gio::Menu::new();
        for (label, target) in fits {
            let item = gio::MenuItem::new(Some(&label), None);
            item.set_action_and_target_value(Some("win.zoom"), Some(&target.to_variant()));
            fit.append_item(&item);
        }
        menu.append_section(None, &fit);
    }
    let to = gio::Menu::new();
    to.append(
        Some(&tr("Zoom to _Selection")),
        Some("win.zoom('selection')"),
    );
    if slides {
        to.append(
            Some(&tr("Zoom to Fit _Content")),
            Some("win.zoom('content')"),
        );
        to.append(Some(&tr("_Auto-Center")), Some("win.auto-center"));
    }
    menu.append_section(None, &to);
    // Pages side by side; slides show one at a time.
    if container == Pages {
        let layout = gio::Menu::new();
        for (label, target) in [(tr("_One Page"), "one"), (tr("_Two Pages"), "two")] {
            let item = gio::MenuItem::new(Some(&label), None);
            item.set_action_and_target_value(Some("win.page-layout"), Some(&target.to_variant()));
            layout.append_item(&item);
        }
        menu.append_section(None, &layout);
    }
    menu
}

/// A pill of the osd style of GNOME, over a corner or the foot of the
/// document (GNM-13).
fn pill(halign: gtk::Align) -> gtk::Box {
    gtk::Box::builder()
        .spacing(2)
        .halign(halign)
        .valign(gtk::Align::End)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .css_classes(["osd", "toolbar", "desk-osd-pill"])
        .build()
}

/// A button of a pill that opens `menu`, with `child` on it. The menu
/// opens beside the pill and not inside it, so that it has the look of a
/// menu: Adwaita draws a popover inside an osd dark (B-176).
fn pill_menu_button(child: &impl IsA<gtk::Widget>, menu: &gio::Menu, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(child)
        .tooltip_text(label)
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::HasPopup(true)]);
    let popover = gtk::PopoverMenu::builder()
        .menu_model(menu)
        .position(gtk::PositionType::Top)
        .build();
    button.connect_clicked(move |button| {
        // The pill floats in an overlay, which holds the menu too.
        let Some(holder) = button.ancestor(gtk::Overlay::static_type()) else {
            return;
        };
        if popover.parent().as_ref() != Some(&holder) {
            popover.unparent();
            popover.set_parent(&holder);
        }
        let Some(bounds) = button.compute_bounds(&holder) else {
            return;
        };
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
            bounds.x() as i32,
            bounds.y() as i32,
            bounds.width() as i32,
            bounds.height() as i32,
        )));
        popover.popup();
    });
    button
}

/// The zoom in a pill over the end corner of a document, between Zoom
/// Out and Zoom In, with `menu` on the percentage (INT-07, NINT-04): the
/// pill, the button of the percentage, and the three parts.
pub fn zoom_pill(menu: &gio::Menu) -> (gtk::Box, gtk::Button, [gtk::Widget; 3]) {
    let zoom_out = gtk::Button::builder()
        .icon_name("zoom-out-symbolic")
        .action_name("win.zoom")
        .action_target(&"out".to_variant())
        .tooltip_text(tr("Zoom Out"))
        .build();
    crate::formatting::labelled(&zoom_out, &tr("Zoom Out"));
    let zoom_in = gtk::Button::builder()
        .icon_name("zoom-in-symbolic")
        .action_name("win.zoom")
        .action_target(&"in".to_variant())
        .tooltip_text(tr("Zoom In"))
        .build();
    crate::formatting::labelled(&zoom_in, &tr("Zoom In"));
    // A label as the child, so that no arrow shows beside it.
    let zoom_label = gtk::Label::builder()
        .label(geometry::zoom_label(geometry::DEFAULT_ZOOM))
        .css_classes(["numeric"])
        .build();
    let zoom = pill_menu_button(&zoom_label, menu, &tr("Zoom"));
    let pill = pill(gtk::Align::End);
    pill.append(&zoom_out);
    pill.append(&zoom);
    pill.append(&zoom_in);
    let parts = [zoom_out.upcast(), zoom.clone().upcast(), zoom_in.upcast()];
    (pill, zoom, parts)
}

/// Shows a zoom on the button of its percentage.
pub fn show_zoom(button: &gtk::Button, zoom: f64) {
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        let text = geometry::zoom_label(zoom);
        label.set_label(&text);
        crate::formatting::labelled(button, &text);
    }
}

/// The controls over the document.
pub struct Controls {
    /// The zoom, between Zoom Out and Zoom In, over the end corner.
    pub zoom: gtk::Button,
    zoom_pill: gtk::Box,
    zoom_parts: [gtk::Widget; 3],
    /// The count, over the foot of the document.
    pub count: gtk::Button,
    count_pill: gtk::Box,
    /// Go to Page, the item `go-to-page` of the View menu.
    pub go_to: gtk::Box,
    /// The field of Go to Page.
    pub page_entry: gtk::Entry,
    /// "of 41", after the field.
    page_count: gtk::Label,
    /// The navigation section of the View menu.
    pub navigation: gio::Menu,
    steps: gio::Menu,
    slides: bool,
    /// Whether a document shows, and whether the preferences show the
    /// count.
    shown: std::cell::Cell<bool>,
    counted: std::cell::Cell<bool>,
}

impl Controls {
    /// The controls of Desk Writer, or with `slides` those of Desk Slides,
    /// which have no count and go to slides (KGNM-14).
    pub fn new_for(slides: bool) -> Self {
        let (zoom_pill, zoom, zoom_parts) = zoom_pill(&zoom_menu(if slides {
            crate::ContainerKind::Slides
        } else {
            crate::ContainerKind::Pages
        }));
        zoom_pill.set_visible(false);

        let count_label = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["numeric"])
            .build();
        let count = pill_menu_button(&count_label, &count_menu(), &tr("Word Count"));
        let count_pill = pill(gtk::Align::Center);
        count_pill.append(&count);
        count_pill.set_visible(false);

        let page_entry = gtk::Entry::builder()
            .width_chars(4)
            .max_width_chars(5)
            .input_purpose(gtk::InputPurpose::Digits)
            .xalign(0.5)
            .build();
        let names = if slides {
            (tr("Go to Slide"), tr("_Go to Slide"))
        } else {
            (tr("Go to Page"), tr("_Go to Page"))
        };
        crate::formatting::labelled(&page_entry, &names.0);
        let go_label = gtk::Label::builder()
            .label(names.1)
            .use_underline(true)
            .mnemonic_widget(&page_entry)
            .xalign(0.0)
            .hexpand(true)
            .build();
        let page_count = gtk::Label::builder()
            .css_classes(["numeric", "dim-label"])
            .build();
        let go_to = gtk::Box::builder()
            .spacing(6)
            .margin_start(12)
            .margin_end(6)
            .margin_top(3)
            .margin_bottom(3)
            .build();
        go_to.append(&go_label);
        go_to.append(&page_entry);
        go_to.append(&page_count);
        let steps = gio::Menu::new();
        fill_steps(&steps, slides, Navigate::Page);
        Self {
            navigation: navigation_menu(slides, &steps),
            steps,
            slides,
            shown: std::cell::Cell::new(false),
            counted: std::cell::Cell::new(true),
            zoom_parts,
            zoom,
            zoom_pill,
            count,
            count_pill,
            go_to,
            page_entry,
            page_count,
        }
    }

    /// Puts the controls over the document, in `overlay`.
    pub fn attach(&self, overlay: &gtk::Overlay) {
        overlay.add_overlay(&self.count_pill);
        overlay.add_overlay(&self.zoom_pill);
    }

    /// Shows or hides the controls, which show only with a document.
    pub fn set_shown(&self, shown: bool) {
        self.shown.set(shown);
        self.zoom_pill.set_visible(shown);
        self.show_count_pill();
    }

    /// Shows the count or not, as the preferences say (DOC-20).
    pub fn set_counted(&self, counted: bool) {
        self.counted.set(counted);
        self.show_count_pill();
    }

    /// Desk Slides has no count (KGNM-14).
    fn show_count_pill(&self) {
        self.count_pill
            .set_visible(self.shown.get() && self.counted.get() && !self.slides);
    }

    /// Puts `widget` in the pill of the zoom, as the size of the slides
    /// of the light table (KINT-09).
    pub fn add_to_zoom(&self, widget: &impl IsA<gtk::Widget>) {
        self.zoom_pill.append(widget);
    }

    /// Shows the zoom, or leaves in its pill only what was added to it.
    pub fn set_zoom_visible(&self, visible: bool) {
        for part in &self.zoom_parts {
            part.set_visible(visible);
        }
    }

    /// Puts the count over the zoom, at the end, while `breakpoint`
    /// applies: in a window too narrow for the two side by side.
    pub fn stack_in(&self, breakpoint: &adw::Breakpoint) {
        breakpoint.add_setter(
            &self.count_pill,
            "halign",
            Some(&gtk::Align::End.to_value()),
        );
        breakpoint.add_setter(&self.count_pill, "margin-bottom", Some(&60.to_value()));
    }

    /// Shows the number of pages or slides after the field of Go to Page.
    pub fn show_page_count(&self, count: usize) {
        let text = tr("of {count}").replace("{count}", &grouped(count));
        if self.page_count.label() != text {
            self.page_count.set_label(&text);
        }
    }

    /// Names the items that go to the previous and the next place after
    /// what they go to.
    pub fn show_navigate(&self, kind: Navigate) {
        fill_steps(&self.steps, self.slides, kind);
    }

    /// Shows the zoom.
    pub fn show_zoom(&self, zoom: f64) {
        show_zoom(&self.zoom, zoom);
    }

    /// Shows the count.
    pub fn show_count(&self, text: &str) {
        let Some(label) = self.count.child().and_downcast::<gtk::Label>() else {
            return;
        };
        if label.label() != text {
            label.set_label(text);
            crate::formatting::labelled(&self.count, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statistics(words: usize, characters: usize) -> Statistics {
        Statistics {
            words,
            characters,
            characters_without_spaces: characters - words.saturating_sub(1),
            paragraphs: 1,
            ..Statistics::default()
        }
    }

    #[test]
    fn doc_20_the_count_is_of_the_selection_when_there_is_one() {
        let all = statistics(26171, 150_000);
        assert_eq!(grouped(26171), "26,171");
        assert_eq!(grouped(171), "171");
        // Hindi groups by three, then by two.
        assert_eq!(group_digits(1_234_567, ",", true), "12,34,567");
        assert_eq!(group_digits(123_456, ",", true), "1,23,456");
        assert_eq!(group_digits(12_345, ",", true), "12,345");
        assert_eq!(group_digits(999, ",", true), "999");
        assert_eq!(group_digits(1_234_567, ".", false), "1.234.567");
        assert_eq!(grouped(1_000_000), "1,000,000");
        assert_eq!(count_label(Count::Words, &all, None, 41), "26,171 words");
        let one = statistics(1, 4);
        assert_eq!(count_label(Count::Words, &one, None, 1), "1 word");
        let selected = statistics(12, 60);
        assert_eq!(
            count_label(Count::Words, &all, Some(&selected), 41),
            "12 words"
        );
        assert_eq!(
            count_label(Count::Characters, &all, Some(&selected), 41),
            "60 characters"
        );
        assert_eq!(
            count_label(Count::Pages, &all, Some(&selected), 41),
            "41 pages"
        );
        assert_eq!(count_label(Count::Paragraphs, &one, None, 1), "1 paragraph");
        for kind in Count::ALL {
            assert_eq!(Count::from_name(kind.name()), kind);
        }
        assert_eq!(Count::from_name("lines"), Count::Words);
    }

    #[test]
    fn doc_07_the_count_names_the_words_and_the_pages() {
        // The count stays in full screen, with the words and the pages.
        let all = statistics(1, 4);
        assert_eq!(count_label(Count::Words, &all, None, 3), "1 word");
        assert_eq!(count_label(Count::Pages, &all, None, 1), "1 page");
    }

    #[test]
    fn int_19_the_view_menu_goes_to_the_places_of_each_kind() {
        for kind in Navigate::ALL {
            let (previous, next) = step_labels(kind);
            assert_ne!(previous, next);
            assert!(!navigate_label(kind).is_empty());
        }
        let steps = gio::Menu::new();
        fill_steps(&steps, false, Navigate::Section);
        assert_eq!(steps.n_items(), 2);
        // Go to Page, the steps, First and Last Page (B-028), Navigate By.
        let menu = navigation_menu(false, &steps);
        assert_eq!(menu.n_items(), 4);
        let ends = menu
            .item_link(2, "section")
            .expect("the first and the last page");
        assert_eq!(ends.n_items(), 2);
        let slides = navigation_menu(true, &steps);
        assert_eq!(slides.n_items(), 3);
    }

    #[test]
    fn b176_the_zoom_menu_opens_outside_the_dark_pill() {
        // Adwaita draws a popover inside an osd dark, so the menu of the
        // percentage must hang from the overlay that holds the pill.
        fn check() -> Vec<bool> {
            let (pill, zoom, _) = zoom_pill(&gio::Menu::new());
            let overlay = gtk::Overlay::new();
            overlay.add_overlay(&pill);
            // The menu pops up from a window that is shown.
            let window = gtk::Window::builder().child(&overlay).build();
            window.present();
            // Before B-176 the percentage was a gtk::MenuButton, whose
            // popover sits inside it from the start.
            if let Some(button) = zoom.dynamic_cast_ref::<gtk::Button>() {
                button.emit_clicked();
            }
            let mut dark = Vec::new();
            let mut todo = vec![overlay.upcast::<gtk::Widget>()];
            while let Some(widget) = todo.pop() {
                if widget.is::<gtk::PopoverMenu>() {
                    let mut up = widget.parent();
                    let mut in_osd = false;
                    while let Some(parent) = up {
                        in_osd |= parent.has_css_class("osd");
                        up = parent.parent();
                    }
                    dark.push(in_osd);
                }
                let mut child = widget.first_child();
                while let Some(c) = child {
                    child = c.next_sibling();
                    todo.push(c);
                }
            }
            window.destroy();
            dark
        }
        let Some(dark) = crate::with_gtk(check) else {
            assert!(std::env::var_os("CI").is_none(), "no display in CI");
            return;
        };
        assert_eq!(dark, [false], "one menu, outside the osd pill");
    }
}

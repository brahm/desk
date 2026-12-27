// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Holds the icons that the apps show, for as long as an app runs.
//!
//! GTK 4.24 loads icons in threads, and keeps the last hundred it looked up. When a
//! thread lets the oldest one go while a widget looks the same icon up, the widget gets
//! an icon that is being freed, and the app closes (B-312). An icon that Desk holds is
//! never freed, so no thread can take it from a widget.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio};

/// The icons of GTK, of Libadwaita and of Desk, each file named after its icon.
const BUNDLES: [&str; 3] = [
    "/org/gtk/libgtk/icons",
    "/org/gnome/Adwaita/icons/scalable/actions",
    "/br/com/brahm/Desk/icons/scalable/actions",
];

/// The icons of the theme of the system that Desk names and no bundle has.
const OF_THE_THEME: [&str; 31] = [
    "audio-x-generic-symbolic",
    "document-edit-symbolic",
    "document-new-symbolic",
    "document-properties-symbolic",
    "format-indent-less-symbolic",
    "format-indent-more-symbolic",
    "format-justify-center-symbolic",
    "format-justify-fill-symbolic",
    "format-justify-left-symbolic",
    "format-justify-right-symbolic",
    "format-text-bold-symbolic",
    "format-text-direction-rtl-symbolic",
    "format-text-italic-symbolic",
    "format-text-strikethrough-symbolic",
    "format-text-underline-symbolic",
    "image-x-generic-symbolic",
    "list-drag-handle-symbolic",
    "media-seek-backward-symbolic",
    "media-seek-forward-symbolic",
    "object-flip-horizontal-symbolic",
    "object-flip-vertical-symbolic",
    "process-stop-symbolic",
    "sidebar-show-right-symbolic",
    "sidebar-show-symbolic",
    "starred-symbolic",
    "tools-check-spelling-symbolic",
    "video-x-generic-symbolic",
    "view-list-bullet-symbolic",
    "view-restore-symbolic",
    "view-sort-ascending-symbolic",
    "view-sort-descending-symbolic",
];

/// The size of the icons of buttons, rows and menus.
// shortcut: icons of other sizes are not held, when a larger one is shown again and again
const SIZE: i32 = 16;

/// Holds the icons for the screens of `display`, and again after the theme changes or
/// a screen comes with another scale.
pub(crate) fn hold(display: &gdk::Display) {
    // The first widget makes the style that all start from. The threads that load icons
    // need it too, and would race to make it.
    drop(gtk::Label::new(None));
    let theme = gtk::IconTheme::for_display(display);
    let monitors = display.monitors();
    let held = Rc::new(RefCell::new(look_up(&theme, &monitors)));
    let (icons, screens) = (held.clone(), monitors.clone());
    theme.connect_changed(move |theme| {
        icons.replace(look_up(theme, &screens));
    });
    monitors.connect_items_changed(move |screens, _, _, _| {
        held.replace(look_up(&theme, screens));
    });
}

/// Looks every icon up as the widgets do, for the scale of each screen.
fn look_up(theme: &gtk::IconTheme, monitors: &gio::ListModel) -> Vec<gtk::IconPaintable> {
    let direction = gtk::Widget::default_direction();
    let names = names();
    let monitors = monitors.iter::<gdk::Monitor>().flatten();
    let scales: BTreeSet<i32> = monitors.map(|m| m.scale_factor()).collect();
    let drawn = gtk::IconLookupFlags::empty();
    let mut icons = Vec::with_capacity(names.len() * scales.len() * 3);
    for scale in scales {
        for name in &names {
            // To GTK an icon is another one for each way to look it up. An image has it
            // loaded in a thread as its style changes, and not as it draws; a style names
            // it alone, without the plain icon that an image falls back to.
            let icon = gio::ThemedIcon::new(name);
            for way in [gtk::IconLookupFlags::PRELOAD, drawn] {
                icons.push(theme.lookup_by_gicon(&icon, SIZE, scale, direction, way));
            }
            icons.push(theme.lookup_icon(name, &[], SIZE, scale, direction, drawn));
        }
    }
    icons
}

/// The names of the icons to hold.
fn names() -> Vec<String> {
    let files = BUNDLES.iter().flat_map(|bundle| {
        gio::resources_enumerate_children(bundle, gio::ResourceLookupFlags::NONE)
            .unwrap_or_default()
    });
    let bundled = files.filter_map(|file| Some(file.strip_suffix(".svg")?.to_owned()));
    bundled.chain(OF_THE_THEME.map(str::to_owned)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The names of icons that the sources under `folder` write.
    fn named(folder: &Path, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                named(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let words = text.split('"').filter(|w| w.ends_with("-symbolic"));
                let of_icons = |w: &&str| {
                    w.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                };
                found.extend(
                    words
                        .filter(of_icons)
                        .filter(|w| *w != "-symbolic")
                        .map(str::to_owned),
                );
            }
        }
    }

    /// B-312: the icons that the three apps name are all held.
    #[test]
    fn b_312_every_icon_that_the_sources_name_is_held() {
        crate::register_icons();
        let names_held = || {
            // GTK registers its own icons with the first theme.
            let _theme = gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
            names()
        };
        let Some(held) = crate::with_gtk(names_held) else {
            return; // no display
        };
        let held = BTreeSet::from_iter(held);
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut found = BTreeSet::new();
        for app in ["desk-ui", "desk-writer", "desk-tables", "desk-slides"] {
            named(&crates.join(app).join("src"), &mut found);
        }
        assert!(found.len() > 50, "the sources were read");
        let left: Vec<_> = found.difference(&held).collect();
        assert!(left.is_empty(), "add to OF_THE_THEME: {left:?}");
    }

    /// B-312: a widget that looks an icon up gets the one that is held.
    #[test]
    fn b_312_a_widget_gets_the_icon_that_is_held() {
        crate::with_gtk(|| {
            crate::register_icons();
            let display = gdk::Display::default().unwrap();
            let theme = gtk::IconTheme::for_display(&display);
            theme.add_resource_path(crate::ICONS);
            let held = look_up(&theme, &display.monitors());
            let of = |name: &str| {
                let icon = theme.lookup_by_gicon(
                    &gio::ThemedIcon::new(name),
                    16,
                    1,
                    gtk::Widget::default_direction(),
                    gtk::IconLookupFlags::PRELOAD,
                );
                held.contains(&icon)
            };
            assert!(of("open-menu-symbolic") && of("format-text-bold-symbolic"));
            assert!(!of("folder-music"), "an icon that Desk does not name");
        });
    }
}

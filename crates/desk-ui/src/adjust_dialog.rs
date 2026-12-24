// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window Adjust Image (OBJ-07, W110), behind the two adjustments of
//! the Image tab: the levels under the histogram of the picture, with Auto
//! Levels, a slider for each adjustment, Enhance and Reset Image.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use desk_model::{Adjustments, ObjectKind, Picture};

use crate::editing::TextEditor;
use crate::formatting::EditorOf;
use crate::i18n::{n_, tr};
use crate::levels_bar::{LevelsBar, Marker};
use crate::rows::SliderRow;

/// An adjustment with a slider: its name, where it starts, and how it is
/// read and set.
pub(crate) struct Slider {
    title: &'static str,
    least: f64,
    get: fn(&Adjustments) -> f64,
    set: fn(&mut Adjustments, f64),
}

/// The two that the Image tab has too.
pub(crate) const EXPOSURE: Slider = Slider {
    title: n_("Exposure"),
    least: -100.0,
    get: |a| f64::from(a.exposure),
    set: |a, v| a.exposure = v as i8,
};
pub(crate) const SATURATION: Slider = Slider {
    title: n_("Saturation"),
    least: -100.0,
    get: |a| f64::from(a.saturation),
    set: |a, v| a.saturation = v as i8,
};
/// The sliders of the window, in its order.
const SLIDERS: [Slider; 10] = [
    EXPOSURE,
    // iWork '09 has it and 16.0 does not (D-133).
    Slider {
        title: n_("Brightness"),
        least: -100.0,
        get: |a| f64::from(a.brightness),
        set: |a, v| a.brightness = v as i8,
    },
    Slider {
        title: n_("Contrast"),
        least: -100.0,
        get: |a| f64::from(a.contrast),
        set: |a, v| a.contrast = v as i8,
    },
    SATURATION,
    Slider {
        title: n_("Highlights"),
        least: 0.0,
        get: |a| f64::from(a.highlights),
        set: |a, v| a.highlights = v as u8,
    },
    Slider {
        title: n_("Shadows"),
        least: 0.0,
        get: |a| f64::from(a.shadows),
        set: |a, v| a.shadows = v as u8,
    },
    Slider {
        title: n_("Sharpness"),
        least: 0.0,
        get: |a| f64::from(a.sharpness),
        set: |a, v| a.sharpness = v as i8,
    },
    Slider {
        title: n_("De-noise"),
        least: 0.0,
        get: |a| f64::from(a.denoise),
        set: |a, v| a.denoise = v as u8,
    },
    Slider {
        title: n_("Temperature"),
        least: -100.0,
        get: |a| f64::from(a.temperature),
        set: |a, v| a.temperature = v as i8,
    },
    Slider {
        title: n_("Tint"),
        least: -100.0,
        get: |a| f64::from(a.tint),
        set: |a, v| a.tint = v as i8,
    },
];

impl Slider {
    /// Its row, which adjusts the selected image.
    pub(crate) fn row(&'static self, editor: EditorOf) -> Rc<SliderRow> {
        let row = SliderRow::new(&tr(self.title), self.least, 100.0);
        row.connect_changed(move |value| {
            if let Some(editor) = editor() {
                editor.adjust_image(self.title, |a| (self.set)(a, value));
            }
        });
        row
    }

    /// Shows its value in its row. A file may hold a sharpness below zero,
    /// which softens the image: the slider then goes down as far.
    pub(crate) fn show(&self, row: &SliderRow, a: &Adjustments) {
        let value = (self.get)(a);
        row.set_least(if value < self.least {
            -100.0
        } else {
            self.least
        });
        row.show(value);
    }
}

/// The selected image and its adjustments.
fn selected(editor: &TextEditor) -> Option<(Picture, Adjustments)> {
    let info = editor.object_info().filter(|info| info.count == 1)?;
    match &info.object.kind {
        ObjectKind::Image(picture) => Some((picture.clone(), info.object.picture.adjust)),
        _ => None,
    }
}

/// Enhance, on and off: it brightens and colors the selected image by its
/// own colors, and leaves the values of the sliders (D-162).
pub(crate) fn enhance(editor: &TextEditor) {
    let Some((picture, adjust)) = selected(editor) else {
        return;
    };
    let enhance = match adjust.enhance {
        Some(_) => None,
        None => match desk_render::histogram(&picture, Adjustments::default()) {
            Some(histogram) => Some(Adjustments::enhancement(&histogram)),
            None => return,
        },
    };
    editor.set_object("Enhance", |object| object.picture.adjust.enhance = enhance);
}

/// Shows in its row whether Enhance is on, by a check mark at its end.
pub(crate) fn show_enhanced(row: &adw::ButtonRow, a: &Adjustments) {
    let on = a.enhance.is_some();
    row.set_end_icon_name(on.then_some("object-select-symbolic"));
    let pressed = match on {
        true => gtk::AccessibleTristate::True,
        false => gtk::AccessibleTristate::False,
    };
    let widget: &gtk::Widget = row.upcast_ref();
    widget.update_state(&[gtk::accessible::State::Pressed(pressed)]);
}

/// Reset Image: takes every adjustment off the selected image.
pub(crate) fn reset(editor: &TextEditor) {
    editor.set_object("Reset Image", |object| {
        object.picture.adjust = Adjustments::default();
    });
}

/// A row that runs one of them.
pub(crate) fn button(title: &str, editor: &EditorOf, run: fn(&TextEditor)) -> adw::ButtonRow {
    let row = adw::ButtonRow::builder().title(title).build();
    let of = editor.clone();
    row.connect_activated(move |_| {
        if let Some(editor) = of() {
            run(&editor);
        }
    });
    row
}

/// What the window shows of the selected image.
pub(crate) struct Content {
    page: adw::PreferencesPage,
    levels: Rc<LevelsBar>,
    auto_levels: gtk::Button,
    rows: Vec<Rc<SliderRow>>,
    enhance: adw::ButtonRow,
    reset: adw::ButtonRow,
}

impl Content {
    fn new(editor: &EditorOf, picture: &Picture) -> Rc<Self> {
        let histogram = desk_render::histogram(picture, Adjustments::default());
        let auto_levels = gtk::Button::builder()
            .label(tr("Auto Levels"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .sensitive(histogram.is_some())
            .build();
        let levels = LevelsBar::new(histogram.clone());
        let top = adw::PreferencesGroup::builder()
            .title(tr("Levels"))
            .header_suffix(&auto_levels)
            .build();
        top.add(levels.widget());
        let adjustments = adw::PreferencesGroup::builder()
            .title(tr("Adjustments"))
            .build();
        let rows: Vec<Rc<SliderRow>> = SLIDERS.iter().map(|s| s.row(editor.clone())).collect();
        for row in &rows {
            adjustments.add(row.row());
        }
        let reset = button(&tr("Reset Image"), editor, reset);
        let enhance = button(&tr("Enhance"), editor, enhance);
        let actions = adw::PreferencesGroup::new();
        actions.add(&enhance);
        actions.add(&reset);
        let page = adw::PreferencesPage::new();
        for group in [&top, &adjustments, &actions] {
            page.add(group);
        }

        let this = Rc::new(Self {
            page,
            levels,
            auto_levels,
            rows,
            enhance,
            reset,
        });
        // The levels are set by the marker that moves alone.
        let of = editor.clone();
        this.levels.connect_moved(move |marker, to| {
            if let Some(editor) = of() {
                editor.adjust_image(
                    match marker {
                        Marker::Black => "Black Point",
                        Marker::Middle => "Middle Point",
                        Marker::White => "White Point",
                    },
                    |a| (a.black, a.middle, a.white) = (to.black, to.middle, to.white),
                );
            }
        });
        let of = editor.clone();
        this.auto_levels.connect_clicked(move |_| {
            if let (Some(editor), Some(histogram)) = (of(), &histogram) {
                editor.set_object("Auto Levels", |object| {
                    object.picture.adjust = object.picture.adjust.auto_levels(histogram);
                });
            }
        });
        this
    }

    /// Shows the adjustments of the image, which Undo changes too.
    pub(crate) fn show(&self, a: &Adjustments) {
        self.levels.show(*a);
        for (slider, row) in SLIDERS.iter().zip(&self.rows) {
            slider.show(row, a);
        }
        show_enhanced(&self.enhance, a);
        self.reset.set_sensitive(!a.is_none());
    }
}

/// Opens Adjust Image for the selected image. What it shows lives as long
/// as the window.
pub(crate) fn open(parent: &impl IsA<gtk::Widget>, of: &EditorOf) -> Weak<Content> {
    let Some((picture, adjust)) = of().as_ref().and_then(selected) else {
        return Weak::new();
    };
    let content = Content::new(of, &picture);
    content.show(&adjust);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&content.page));
    let dialog = adw::Dialog::builder()
        .title(tr("Adjust Image"))
        .content_width(430)
        .content_height(860)
        .child(&view)
        .build();
    let shown = Rc::downgrade(&content);
    let content = RefCell::new(Some(content));
    dialog.connect_closed(move |_| {
        content.replace(None);
    });
    dialog.present(Some(parent));
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::DocumentView;
    use desk_model::Document;

    /// An editor with a picture selected.
    fn with_a_picture() -> TextEditor {
        let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 40, 20).unwrap();
        {
            let cr = gtk::cairo::Context::new(&surface).unwrap();
            cr.set_source_rgb(0.3, 0.2, 0.2);
            cr.paint().unwrap();
        }
        let mut png = Vec::new();
        surface.write_to_png(&mut png).unwrap();
        let editor = TextEditor::new(&DocumentView::new(), Document::new_word_processing());
        editor.insert_picture_at(Picture::from_png(png).unwrap(), Some((0, 100.0, 100.0)));
        editor
    }

    // One window for the three apps: W110, T157 and S097.
    #[test]
    fn b124_images_ac16_ac17_ac19_the_window_adjusts_the_image() {
        crate::with_gtk(|| {
            let editor = with_a_picture();
            let adjust = |editor: &TextEditor| selected(editor).unwrap().1;
            let of: EditorOf = {
                let editor = editor.clone();
                Rc::new(move || Some(editor.clone()))
            };
            let window = Content::new(&of, &selected(&editor).unwrap().0);
            let show = || window.show(&adjust(&editor));
            show();
            assert!(!window.reset.is_sensitive(), "nothing to take off");
            let row = |title: &str| {
                let at = SLIDERS.iter().position(|s| s.title == title).unwrap();
                window.rows[at].clone()
            };
            // Each slider sets its own, and its moves are one step.
            for value in [10.0, 25.0, 40.0] {
                row("Shadows").slide(value);
            }
            assert_eq!(adjust(&editor).shadows, 40);
            editor.undo();
            assert_eq!(adjust(&editor).shadows, 0);
            editor.redo();
            row("Brightness").slide(20.0);
            assert_eq!(adjust(&editor).brightness, 20);
            editor.undo();
            row("Exposure").slide(-30.0);
            row("De-noise").slide(15.0);
            let a = adjust(&editor);
            assert_eq!((a.shadows, a.exposure, a.denoise), (40, -30, 15));
            // The window shows what Undo leaves.
            editor.undo();
            show();
            assert_eq!(row("De-noise").value(), 0.0);
            assert_eq!(row("Exposure").value(), -30.0);
            assert!(window.reset.is_sensitive());
            // A file may hold an image that is softened.
            for (sharpness, typed, set) in [(-20, -5.0, -5), (0, -5.0, 0)] {
                editor.set_object("Adjust Image", |object| {
                    object.picture.adjust.sharpness = sharpness;
                });
                show();
                assert_eq!(row("Sharpness").value(), f64::from(sharpness));
                row("Sharpness").slide(typed);
                assert_eq!(adjust(&editor).sharpness, set);
            }
            // The markers of the levels, and Auto Levels.
            window.levels.drag(Marker::Black, 20.0);
            window.levels.drag(Marker::Middle, 90.0);
            let a = adjust(&editor);
            assert_eq!((a.black, a.middle, a.white), (20, 90, 255));
            window.auto_levels.emit_clicked();
            // One color has no darkest and lightest: the levels stay.
            assert_eq!(adjust(&editor).black, 20);
            // Enhance goes on and off, and the sliders keep their values.
            let before = adjust(&editor);
            enhance(&editor);
            let a = adjust(&editor);
            assert!(a.enhance.is_some_and(|(exposure, _)| exposure > 0));
            assert_eq!(Adjustments { enhance: None, ..a }, before);
            show();
            let checked = || window.enhance.end_icon_name().is_some();
            assert!(checked());
            enhance(&editor);
            show();
            assert!(adjust(&editor) == before && !checked());
            reset(&editor);
            assert!(adjust(&editor).is_none());
        });
    }
}

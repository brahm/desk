// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Equation group of the Style tab, for the selected equations (W104,
//! T153, S113), as the mockup `format-equation-style` draws it: Edit
//! Equation, the size of the text and its color.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

use crate::editing::ObjectInfo;
use crate::fill_rows::DIFFERENT;
use crate::formatting::{EditorOf, from_gdk, labelled, to_gdk};
use crate::i18n::tr;
use crate::inspector::Context;
use crate::rows::{self, NumberRow, Unit};

/// The largest size of text, in points, as that of the Font group.
const LARGEST: f64 = 1638.0;

/// The Equation group of the Inspector.
pub struct EquationGroup {
    group: adw::PreferencesGroup,
    edit: adw::ActionRow,
    size: Rc<NumberRow>,
    color: gtk::ColorDialogButton,
    editor: EditorOf,
    updating: Cell<bool>,
}

impl EquationGroup {
    pub fn new(editor: EditorOf) -> Rc<Self> {
        let edit = rows::command(&tr("Edit Equation"), &tr("Edit…"));
        edit.set_action_name(Some("win.edit-equation"));
        let size = NumberRow::new(&tr("Size"), 1.0, LARGEST);
        size.set_unit(Unit::Points, &tr("Points"));
        size.spin().set_digits(1);
        let name = tr("Color");
        let color = gtk::ColorDialogButton::builder()
            .dialog(&gtk::ColorDialog::builder().title(&name).build())
            .build();
        labelled(&color, &name);
        let color_row = adw::ActionRow::builder().title(&name).build();
        let colors = crate::color_popover::button(&color, &name);
        colors.set_valign(gtk::Align::Center);
        color_row.add_suffix(&colors);
        color_row.set_activatable_widget(Some(&colors));
        let group = adw::PreferencesGroup::builder()
            .title(tr("Equation"))
            .build();
        group.add(&edit);
        size.add_to(&group);
        group.add(&color_row);
        let this = Rc::new(Self {
            group,
            edit,
            size,
            color,
            editor,
            updating: Cell::new(false),
        });
        let weak = Rc::downgrade(&this);
        this.size.connect_changed(move |size| {
            if let Some(editor) = weak.upgrade().and_then(|this| (this.editor)()) {
                editor.set_equation_size(size);
            }
        });
        let weak = Rc::downgrade(&this);
        this.color.connect_rgba_notify(move |color| {
            let Some(this) = weak.upgrade().filter(|this| !this.updating.get()) else {
                return;
            };
            if let Some(editor) = (this.editor)() {
                editor.set_equation_color(from_gdk(&color.rgba()));
            }
        });
        this
    }

    /// The group, to put in the Inspector.
    pub fn widget(&self) -> &gtk::Widget {
        self.group.upcast_ref()
    }

    /// Shows the selected equations, or hides the group when what is
    /// selected is not one.
    pub fn show(&self, info: Option<&ObjectInfo>) {
        let shown = info.filter(|info| Context::of(Some(info)) == Context::Equation);
        self.group.set_visible(shown.is_some());
        let (Some(info), Some(editor)) = (shown, (self.editor)()) else {
            return;
        };
        self.group.set_sensitive(!info.all_locked);
        self.edit.set_visible(info.count == 1);
        let (size, color) = editor.equation_look();
        self.size.show(size);
        self.updating.set(true);
        let color = color.map_or(DIFFERENT, to_gdk);
        if self.color.rgba() != color {
            self.color.set_rgba(&color);
        }
        self.updating.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::TextEditor;
    use crate::view::DocumentView;
    use desk_model::{Anchor, Document, Equation, ObjectKind, Rgba};

    #[test]
    fn b124_equations_ac1_to_ac5_w104_t153_s113_the_size_and_the_color() {
        crate::with_gtk(|| {
            // W104, T153, S113: on a page, on a sheet and on a slide.
            for document in [
                Document::new_word_processing(),
                Document::new_spreadsheet("Sheet", "Table"),
                Document::new_presentation(),
            ] {
                sets_an_equation(document);
            }
        });
    }

    fn sets_an_equation(document: Document) {
        let editor = TextEditor::new(&DocumentView::new(), document);
        let of = editor.clone();
        let pane = EquationGroup::new(Rc::new(move || Some(of.clone())));
        let show = || pane.show(editor.object_info().as_ref());
        show();
        assert!(!pane.group.is_visible());
        let equation = |latex: &str| Equation {
            mathml: desk_math::latex_to_mathml(latex, true).unwrap().into(),
            latex: Some(latex.into()),
        };
        let select_last = || {
            let last = editor.document().objects().iter().last().unwrap().id;
            editor.select_objects(vec![last]);
            // One in the line of the text is formatted with it.
            if editor.object_info().unwrap().object.anchor == Anchor::InText {
                show();
                assert!(!pane.group.is_visible());
                editor.set_objects_inline(false);
            }
            show();
            last
        };
        let size_of = |id| {
            editor
                .document()
                .objects()
                .get(id)
                .unwrap()
                .frame
                .width
                .to_pt()
        };
        editor.insert_equation(equation("\\frac{a}{b + c}"));
        let first = select_last();
        assert!(pane.group.is_visible() && pane.edit.is_visible());
        let (width, size) = (size_of(first), pane.size.spin().value());
        assert!(size > 1.0);
        pane.size.spin().set_value(size * 2.0);
        assert!((size_of(first) - width * 2.0).abs() < 0.5);
        show();
        assert_eq!(pane.size.spin().value(), size * 2.0);
        // The first color of an equation is black.
        let color = Rgba::rgb(0x26, 0xa2, 0x69);
        assert_eq!(from_gdk(&pane.color.rgba()), Rgba::BLACK);
        pane.color.set_rgba(&to_gdk(color));
        assert_eq!(editor.equation_look().1, Some(color));
        // Written again, it keeps both.
        editor.change_equation(equation("x + y"));
        show();
        assert_eq!(pane.size.spin().value(), size * 2.0);
        assert_eq!(from_gdk(&pane.color.rgba()), color);

        // Two that differ show neither, and take both from the rows.
        editor.select_objects(Vec::new());
        editor.insert_equation(equation("z"));
        let second = select_last();
        editor.select_objects(vec![first, second]);
        show();
        assert!(!pane.edit.is_visible());
        assert_eq!(editor.equation_look(), (None, None));
        editor.set_equation_size(18.0);
        editor.set_equation_color(color);
        assert_eq!(editor.equation_look(), (Some(18.0), Some(color)));
        editor.set_move_with_text(false);
        editor.lock_objects(true);
        show();
        assert!(!pane.group.is_sensitive());
        let kind = &editor.document().objects().get(first).unwrap().kind.clone();
        assert!(matches!(kind, ObjectKind::Equation(e) if e.latex.as_deref() == Some("x + y")));
    }
}

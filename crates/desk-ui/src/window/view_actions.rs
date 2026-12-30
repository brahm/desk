// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The actions of the View menu, of the sidebar and of the Inspector.

use super::*;

impl DocumentWindow {
    /// What the pages show besides the text: the invisibles, the layout, the
    /// rulers, the outline and Screen View.
    pub(super) fn add_view_actions(self: &Rc<Self>) {
        let invisibles = gio::SimpleAction::new_stateful("invisibles", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        invisibles.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            if let Some(editor) = this.editor() {
                editor.set_show_invisibles(on);
            }
        });
        self.actions.add_action(&invisibles);

        // The lines between linked text boxes, which Pages '09 has and Pages
        // 16.0 does not: they show when asked (VMI-03, D-166).
        let lines = gio::SimpleAction::new_stateful("connection-lines", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        lines.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            if let Some(editor) = this.editor() {
                editor.set_show_connection_lines(on);
            }
        });
        self.actions.add_action(&lines);

        // The outlines of the body, the columns, the headers, the footers
        // and the text boxes (INT-09).
        let layout = gio::SimpleAction::new_stateful("show-layout", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        layout.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            if let Some(editor) = this.editor() {
                editor.set_show_layout(on);
            }
            // As in Pages, Show Layout shows the rulers too, and Hide
            // Layout hides them.
            this.actions.change_action_state("ruler", &on.to_variant());
        });
        self.actions.add_action(&layout);

        // The rulers show in a word processing document (INT-02).
        let ruler = gio::SimpleAction::new_stateful("ruler", None, &true.to_variant());
        let weak = Rc::downgrade(self);
        ruler.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            this.show_rulers();
        });
        self.actions.add_action(&ruler);

        // View ▸ Guides (OBJ-28): the guides of the pages, and those of
        // the page templates. And the marks of the comments (NS-0247,
        // KS-0219).
        type Show = fn(&TextEditor, bool);
        let toggles: [(&str, Show); 3] = [
            ("show-comments", TextEditor::set_show_comments),
            ("show-guides", TextEditor::set_show_guides),
            ("show-template-guides", TextEditor::set_show_template_guides),
        ];
        for (name, show) in toggles {
            let action = gio::SimpleAction::new_stateful(name, None, &true.to_variant());
            let weak = Rc::downgrade(self);
            action.connect_change_state(move |action, value| {
                let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
                else {
                    return;
                };
                action.set_state(&on.to_variant());
                if let Some(editor) = this.editor() {
                    show(&editor, on);
                }
            });
            self.actions.add_action(&action);
        }
        type Change = fn(&TextEditor);
        let changes: [(&str, Change); 3] = [
            ("clear-guides", TextEditor::clear_guides),
            ("copy-guides", TextEditor::copy_guides),
            ("paste-guides", TextEditor::paste_guides),
        ];
        for (name, change) in changes {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade()
                    && let Some(editor) = this.editor()
                {
                    change(&editor);
                    this.apply_rules();
                }
            });
            self.actions.add_action(&action);
        }

        // The document as an outline, or as pages (TXT-14).
        let outline = gio::SimpleAction::new_stateful("outline", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        outline.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            if on {
                this.actions
                    .change_action_state("screen-view", &false.to_variant());
            }
            this.show_outline(on);
        });
        self.actions.add_action(&outline);

        // View ▸ Screen View: the text in one flow as wide as the window,
        // without pages (PXV-01).
        let screen = gio::SimpleAction::new_stateful("screen-view", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        screen.connect_change_state(move |action, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            action.set_state(&on.to_variant());
            this.show_screen_view(on);
        });
        self.actions.add_action(&screen);

        // View ▸ Text Size, in Screen View: Auto, Bigger and Smaller.
        let text_size = gio::SimpleAction::new("text-size", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        text_size.connect_activate(move |_, parameter| {
            let (Some(this), Some(value)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
            else {
                return;
            };
            let zoom = this.view.zoom();
            this.view.set_zoom(match value.as_str() {
                "bigger" => geometry::text_bigger(zoom),
                "smaller" => geometry::text_smaller(zoom),
                _ => geometry::text_size_auto(f64::from(this.window().width())),
            });
        });
        self.actions.add_action(&text_size);

        // Edit ▸ Delete Page, after asking (TXT-02).
        let delete_page = gio::SimpleAction::new("delete-page", None);
        let weak = Rc::downgrade(self);
        delete_page.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.delete_page();
            }
        });
        self.actions.add_action(&delete_page);
    }

    /// Previous and Next, what they go to, the first and the last page, and
    /// what the count over the document counts.
    pub(super) fn add_navigation_actions(self: &Rc<Self>) {
        // The previous and the next place, in the View menu, and what
        // they go to (INT-19).
        let navigate_by = gio::SimpleAction::new_stateful(
            "navigate-by",
            Some(glib::VariantTy::STRING),
            &"page".to_variant(),
        );
        let weak = Rc::downgrade(self);
        navigate_by.connect_activate(move |action, parameter| {
            let (Some(this), Some(value)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
            else {
                return;
            };
            action.set_state(&value.to_variant());
            let kind = crate::editing::Navigate::from_name(&value);
            this.controls.show_navigate(kind);
            this.apply_rules();
        });
        self.actions.add_action(&navigate_by);
        // What the count over the document counts (DOC-20), kept in the
        // preferences for every window.
        let count = gio::SimpleAction::new_stateful(
            "count",
            Some(glib::VariantTy::STRING),
            &preferences::get().count.to_variant(),
        );
        let weak = Rc::downgrade(self);
        count.connect_activate(move |action, parameter| {
            let (Some(this), Some(value)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
            else {
                return;
            };
            let kind = crate::document_controls::Count::from_name(&value);
            action.set_state(&kind.name().to_variant());
            this.show_count();
            preferences::change(|p| p.count = kind.name().to_owned());
        });
        self.actions.add_action(&count);
        let navigate = gio::SimpleAction::new("navigate", Some(glib::VariantTy::BOOLEAN));
        let weak = Rc::downgrade(self);
        navigate.connect_activate(move |_, parameter| {
            let (Some(this), Some(forward)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<bool>()))
            else {
                return;
            };
            if let Some(editor) = this.editor()
                && !editor.navigate(this.navigates_by(), forward)
            {
                this.window().error_bell();
            }
        });
        self.actions.add_action(&navigate);
        // First Page and Last Page (B-028).
        let ends = gio::SimpleAction::new("go-to-page-end", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(self);
        ends.connect_activate(move |_, parameter| {
            let (Some(this), Some(end)) =
                (weak.upgrade(), parameter.and_then(|p| p.get::<String>()))
            else {
                return;
            };
            if let Some(editor) = this.editor() {
                let page = match end.as_str() {
                    "first" => 0,
                    _ => this.view.page_count().saturating_sub(1),
                };
                editor.go_to_page(page);
                editor.focus();
            }
        });
        self.actions.add_action(&ends);
    }

    /// The sidebar with its pages, and the Inspector.
    pub(super) fn add_pane_actions(self: &Rc<Self>) {
        // The sidebar, with the page it shows (GNM-12), and its pages:
        // the page thumbnails (INT-19), the styles (INT-18), the comments
        // and the search results (TXT-13).
        let sidebar = gio::SimpleAction::new_stateful("sidebar", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        sidebar.connect_change_state(move |_, value| {
            if let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>())) {
                this.nav_split.set_show_sidebar(on);
            }
        });
        self.actions.add_action(&sidebar);
        for &(page, name) in self.nav_pages() {
            let action = gio::SimpleAction::new_stateful(name, None, &false.to_variant());
            let weak = Rc::downgrade(self);
            action.connect_change_state(move |_, value| {
                let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
                else {
                    return;
                };
                if on {
                    this.nav.set_page(page);
                    this.nav_split.set_show_sidebar(true);
                } else if this.nav.page() == page {
                    this.nav_split.set_show_sidebar(false);
                }
                this.sync_nav();
            });
            self.actions.add_action(&action);
        }
        let weak = Rc::downgrade(self);
        self.nav.connect_page_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.sync_nav();
            }
        });
        let weak = Rc::downgrade(self);
        self.nav_split.connect_show_sidebar_notify(move |split| {
            if let Some(this) = weak.upgrade() {
                this.sync_nav();
                this.focus_after(split);
            }
        });

        let inspector = gio::SimpleAction::new_stateful("inspector", None, &false.to_variant());
        let weak = Rc::downgrade(self);
        inspector.connect_change_state(move |_, value| {
            let (Some(this), Some(on)) = (weak.upgrade(), value.and_then(|v| v.get::<bool>()))
            else {
                return;
            };
            this.show_side(on);
        });
        self.actions.add_action(&inspector);

        // The sidebar also closes by itself on a narrow window.
        let weak = Rc::downgrade(self);
        self.split.connect_show_sidebar_notify(move |split| {
            if let Some(this) = weak.upgrade() {
                this.sync_side();
                this.focus_after(split);
            }
        });
        // The Inspector takes the width of what it shows, and the
        // narrowest below 720 px, where it covers the pages (AC-17).
        let weak = Rc::downgrade(self);
        self.inspector.connect_resized(move || {
            if let Some(this) = weak.upgrade() {
                this.fit_side();
                this.sync_inspector_tabs();
            }
        });
        let weak = Rc::downgrade(self);
        self.nav_split.connect_collapsed_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.fit_side();
            }
        });
    }
}

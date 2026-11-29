// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The password to open a document (W026, DOC-08): asked for when a
//! document that has one opens, and set, changed or removed from the main
//! menu, as File > Set Password and Change Password of Pages 15.4 do, with
//! Password, Verify and Password Hint. Touch ID stays out (D-005).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

use crate::Protection;
use crate::i18n::tr;

/// What the password dialog chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// The document takes this password, and its hint.
    Set(Protection),
    /// The document opens with no password.
    Remove,
}

fn boxed_list() -> gtk::ListBox {
    gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build()
}

fn password_row(title: &str) -> adw::PasswordEntryRow {
    adw::PasswordEntryRow::builder()
        .title(title)
        .use_underline(true)
        .activates_default(true)
        .build()
}

/// Asks for the password of the document `name`, with its hint, and
/// saying the one given was wrong when `wrong`; then calls `given` with
/// the password, or with none when the dialog is cancelled.
pub(crate) fn ask(
    window: &impl IsA<gtk::Widget>,
    name: &str,
    hint: Option<&str>,
    wrong: bool,
    given: impl FnOnce(Option<String>) + 'static,
) {
    let body = if wrong {
        tr("The password is incorrect. Try again.")
    } else {
        tr("Enter the password to open “{name}”.").replace("{name}", name)
    };
    let dialog = adw::AlertDialog::new(Some(&tr("Password Required")), Some(&body));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let list = boxed_list();
    let password = password_row(&tr("_Password"));
    list.append(&password);
    content.append(&list);
    if let Some(hint) = hint {
        let label = gtk::Label::builder()
            .label(tr("Hint: {hint}").replace("{hint}", hint))
            .wrap(true)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build();
        content.append(&label);
    }
    dialog.set_extra_child(Some(&content));
    dialog.add_response("cancel", &tr("_Cancel"));
    dialog.add_response("open", &tr("_Open"));
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("open", false);
    let weak = dialog.downgrade();
    password.connect_changed(move |row| {
        if let Some(dialog) = weak.upgrade() {
            dialog.set_response_enabled("open", !row.text().is_empty());
        }
    });
    let given = Cell::new(Some(given));
    let typed = password.clone();
    dialog.connect_response(None, move |_, response| {
        if let Some(given) = given.take() {
            given((response == "open").then(|| typed.text().to_string()));
        }
    });
    dialog.present(Some(window));
    password.grab_focus();
}

/// Whether the fields of a password dialog let it set the password: a
/// new password, the same twice, and the old one when there is one.
fn can_set(old: Option<&str>, typed_old: &str, new: &str, verify: &str) -> bool {
    !new.is_empty() && new == verify && old.is_none_or(|old| old == typed_old)
}

/// Sets the password of a document, or changes or removes the one it has
/// in `current`, which is asked for first, and calls `chosen` with what
/// was chosen.
pub(crate) fn choose(
    window: &impl IsA<gtk::Widget>,
    current: Option<&Protection>,
    chosen: impl FnOnce(Change) + 'static,
) {
    let changing = current.is_some();
    let (heading, body) = if changing {
        (
            tr("Change Password"),
            tr("Enter the password of the document, then a new one, or remove the password."),
        )
    } else {
        (
            tr("Set Password"),
            tr("A password is needed to open the document."),
        )
    };
    let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
    let list = boxed_list();
    let old = changing.then(|| {
        let row = password_row(&tr("_Old Password"));
        list.append(&row);
        row
    });
    let new = password_row(&if changing {
        tr("_New Password")
    } else {
        tr("_Password")
    });
    list.append(&new);
    let verify = password_row(&tr("_Verify"));
    list.append(&verify);
    let hint = adw::EntryRow::builder()
        .title(tr("Password _Hint"))
        .use_underline(true)
        .activates_default(true)
        .text(current.map(|c| c.hint.as_str()).unwrap_or_default())
        .build();
    list.append(&hint);
    dialog.set_extra_child(Some(&list));
    dialog.add_response("cancel", &tr("_Cancel"));
    if changing {
        dialog.add_response("remove", &tr("_Remove Password"));
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_response_enabled("remove", false);
    }
    let set = if changing {
        tr("C_hange Password")
    } else {
        tr("_Set Password")
    };
    dialog.add_response("set", &set);
    dialog.set_response_appearance("set", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("set"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("set", false);
    let old_password = current.map(|c| c.password.clone());
    let update = {
        let weak = dialog.downgrade();
        let (old, new, verify, old_password) = (
            old.clone(),
            new.clone(),
            verify.clone(),
            old_password.clone(),
        );
        Rc::new(move || {
            let Some(dialog) = weak.upgrade() else { return };
            let typed_old = old
                .as_ref()
                .map(|r| r.text().to_string())
                .unwrap_or_default();
            dialog.set_response_enabled(
                "set",
                can_set(
                    old_password.as_deref(),
                    &typed_old,
                    &new.text(),
                    &verify.text(),
                ),
            );
            if changing {
                dialog.set_response_enabled(
                    "remove",
                    old_password.as_deref() == Some(typed_old.as_str()),
                );
            }
        })
    };
    for row in old.iter().chain([&new, &verify]) {
        let update = update.clone();
        row.connect_changed(move |_| update());
    }
    let chosen = Cell::new(Some(chosen));
    let typed = new.clone();
    dialog.connect_response(None, move |_, response| {
        let change = match response {
            "set" => Change::Set(Protection {
                password: typed.text().to_string(),
                hint: hint.text().trim().to_owned(),
            }),
            "remove" => Change::Remove,
            _ => return,
        };
        if let Some(chosen) = chosen.take() {
            chosen(change);
        }
    });
    dialog.present(Some(window));
    match &old {
        Some(row) => row.grab_focus(),
        None => new.grab_focus(),
    };
}

/// Require Password to Open in an export, with Password and Verify, as
/// the PDF and Word tabs of Export To of Pages 15.4 have it (W172, W173,
/// EXP-08). The password of the document does not go to the copy.
pub(crate) struct ExportPassword {
    switch: adw::SwitchRow,
    password: adw::PasswordEntryRow,
    verify: adw::PasswordEntryRow,
}

impl ExportPassword {
    /// The rows, at the end of `list`; the fields show when the switch is
    /// on.
    pub fn new(list: &gtk::ListBox) -> Self {
        let switch = adw::SwitchRow::builder()
            .title(tr("Require _Password to Open"))
            .use_underline(true)
            .build();
        let password = password_row(&tr("_Password"));
        let verify = password_row(&tr("_Verify"));
        for row in [&password, &verify] {
            switch
                .bind_property("active", row, "visible")
                .sync_create()
                .build();
        }
        list.append(&switch);
        list.append(&password);
        list.append(&verify);
        Self {
            switch,
            password,
            verify,
        }
    }

    /// Whether the export can go: with no password, or one typed twice.
    pub fn valid(&self) -> bool {
        !self.switch.is_active() || can_set(None, "", &self.password.text(), &self.verify.text())
    }

    /// Turns `response` of `dialog` on only while the rows are valid.
    pub fn enable_when_valid(&self, dialog: &adw::AlertDialog, response: &'static str) {
        let rows = Rc::new(Self {
            switch: self.switch.clone(),
            password: self.password.clone(),
            verify: self.verify.clone(),
        });
        let weak = dialog.downgrade();
        let update = move || {
            if let Some(dialog) = weak.upgrade() {
                dialog.set_response_enabled(response, rows.valid());
            }
        };
        let on_switch = update.clone();
        self.switch.connect_active_notify(move |_| on_switch());
        for row in [&self.password, &self.verify] {
            let update = update.clone();
            row.connect_changed(move |_| update());
        }
    }

    /// The password asked for, if any.
    pub fn password(&self) -> Option<String> {
        (self.switch.is_active() && self.valid()).then(|| self.password.text().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::can_set;

    #[test]
    fn doc_08_a_password_is_set_typed_twice_after_the_old_one() {
        assert!(can_set(None, "", "pão", "pão"));
        assert!(!can_set(None, "", "", ""));
        assert!(!can_set(None, "", "pão", "pao"));
        assert!(can_set(Some("velha"), "velha", "nova", "nova"));
        assert!(!can_set(Some("velha"), "velho", "nova", "nova"));
    }
}

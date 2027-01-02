// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The field where a formula is typed, with its functions and references as
//! tokens among the text (NFOR-05, T103-formula-editor). Its text is that of
//! the formula without the `=`, and a token stands for a part of it.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use desk_model::table::{Expr, PieceKind, function, pieces};
use gtk::{gdk, glib};

use crate::function_words::about;

/// The colors that tell the references of a formula apart, in the field and
/// on their cells: the blue, the green, the orange, the purple, the red and
/// the yellow of GNOME. After the last comes the first again.
pub(crate) const COLORS: [(u8, u8, u8); 6] = [
    (0x35, 0x84, 0xe4),
    (0x2e, 0xc2, 0x7e),
    (0xff, 0x78, 0x00),
    (0x91, 0x41, 0xac),
    (0xe0, 0x1b, 0x24),
    (0xe5, 0xa5, 0x0a),
];

/// How many letters of the name of a reference show.
const LONGEST: usize = 40;

/// The most steps that Undo has inside the field.
const MOST_STEPS: usize = 200;

/// What a token stands for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stands {
    /// A function, by its name in capitals.
    Function(String),
    /// Some cells, as the document keeps their name, with the place of their
    /// color in [`COLORS`].
    Reference(Expr, usize),
    /// An argument that is still to fill (T104).
    Blank {
        /// The function that it is of, or nothing.
        function: &'static str,
        /// Its name in the function.
        name: String,
        /// Whether it may be left out.
        optional: bool,
    },
}

/// A token of the formula.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Token {
    /// The part of the text, in bytes.
    pub range: Range<usize>,
    /// What it shows.
    pub label: String,
    /// What it stands for.
    pub stands: Stands,
}

/// The tokens of a text.
type Read = dyn Fn(&str) -> Vec<Token>;
/// The popover of a token.
type Menu = dyn Fn(&Token) -> Option<gtk::Popover>;

/// What the field asks for.
pub(crate) struct Answers {
    /// The tokens of a text.
    pub read: Box<Read>,
    /// The popover that the arrow of a token opens.
    pub menu: Box<Menu>,
    /// Called when the text changes.
    pub changed: Box<dyn Fn()>,
    /// Called once GTK is done with a key or a click, with whether the cursor
    /// or the selection moved with nothing told.
    pub settled: Box<dyn Fn(bool)>,
}

/// A token in the field: its place, the text that it is and what it shows.
struct Placed {
    anchor: gtk::TextChildAnchor,
    text: String,
    token: Token,
    widget: gtk::Box,
}

/// The field.
pub(crate) struct FormulaField {
    view: gtk::TextView,
    placed: RefCell<Vec<Placed>>,
    /// The rest of the name that is being typed, after the cursor.
    rest: gtk::Label,
    answers: RefCell<Option<Answers>>,
    /// Whether it shows no tokens.
    plain: Cell<bool>,
    /// Whether the text is being changed here and not by the person.
    filling: Cell<bool>,
    /// Whether the tokens will be looked for once GTK is done.
    waiting: Cell<bool>,
    /// The text and the selection when it last told of a change.
    told: RefCell<(String, Range<usize>)>,
    /// The texts typed before, each with the place of the cursor, and which of
    /// them shows.
    steps: RefCell<Vec<(String, usize)>>,
    step: Cell<usize>,
}

/// A formula with the signs that people write for its operators: `×` for `*`,
/// and so on (NFOR-06).
pub(crate) fn with_signs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    // The sign between the columns of an array where a comma is that of the
    // decimals.
    for piece in pieces(&text.replace('\\', ",")) {
        let sign = match piece.kind {
            PieceKind::Operator("*") => "×",
            PieceKind::Operator("/") => "÷",
            PieceKind::Operator("<=") => "≤",
            PieceKind::Operator(">=") => "≥",
            PieceKind::Operator("<>") => "≠",
            _ => continue,
        };
        out.push_str(text.get(from..piece.range.start).unwrap_or_default());
        out.push_str(sign);
        from = piece.range.end;
    }
    out.push_str(text.get(from..).unwrap_or_default());
    out
}

impl FormulaField {
    pub(crate) fn new(name: &str) -> Rc<Self> {
        let view = gtk::TextView::builder()
            .valign(gtk::Align::Center)
            .wrap_mode(gtk::WrapMode::WordChar)
            .accepts_tab(false)
            .css_classes(["formula-field"])
            .build();
        view.update_property(&[gtk::accessible::Property::Label(name)]);
        // The steps of the field are its own: those of GTK forget the tokens.
        view.buffer().set_enable_undo(false);
        let rest = gtk::Label::builder()
            .css_classes(["dimmed"])
            .can_target(false)
            .visible(false)
            .build();
        view.add_overlay(&rest, 0, 0);
        let field = Rc::new(Self {
            view,
            rest,
            placed: RefCell::default(),
            answers: RefCell::default(),
            plain: Cell::default(),
            filling: Cell::default(),
            waiting: Cell::default(),
            told: RefCell::default(),
            steps: RefCell::default(),
            step: Cell::default(),
        });
        let weak = Rc::downgrade(&field);
        field.view.buffer().connect_changed(move |_| {
            if let Some(field) = weak.upgrade().filter(|field| !field.filling.get()) {
                field.raise_text();
                field.keep_step();
                field.wait();
                field.tell();
            }
        });
        let weak = Rc::downgrade(&field);
        field
            .view
            .buffer()
            .connect_mark_set(move |buffer, _, mark| {
                let moved = [buffer.get_insert(), buffer.selection_bound()].contains(mark);
                if let Some(field) = weak.upgrade().filter(|field| moved && !field.filling.get()) {
                    field.wait();
                }
            });
        field.keep_clipboard();
        // A press inside the selection starts a new one: GTK would drag the
        // text without its tokens.
        let press = gtk::GestureClick::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        press.connect_pressed(|press, _, _, _| {
            let view = press.widget().and_downcast::<gtk::TextView>();
            if let Some(buffer) = view.map(|view| view.buffer()) {
                let at = buffer.iter_at_mark(&buffer.get_insert());
                buffer.place_cursor(&at);
            }
        });
        field.view.add_controller(press);
        field
    }

    /// The widget of the field.
    pub(crate) fn widget(&self) -> &gtk::TextView {
        &self.view
    }

    /// What answers the field, from now on.
    pub(crate) fn connect(&self, answers: Answers) {
        *self.answers.borrow_mut() = Some(answers);
    }

    fn tell(&self) {
        self.told.replace((self.text(), self.selected()));
        if let Some(answers) = &*self.answers.borrow() {
            (answers.changed)();
        }
    }

    /// Cut, Copy and Paste with the text of the tokens.
    fn keep_clipboard(self: &Rc<Self>) {
        let copy = |field: &Weak<Self>, cut: bool| {
            let Some(field) = field.upgrade() else { return };
            let (text, selected) = (field.text(), field.selected());
            if selected.is_empty() {
                return;
            }
            field.view.clipboard().set_text(&text[selected.clone()]);
            if cut && field.view.is_editable() {
                field.splice(selected, "");
            }
        };
        let weak = Rc::downgrade(self);
        self.view.connect_copy_clipboard(move |view| {
            view.stop_signal_emission_by_name("copy-clipboard");
            copy(&weak, false);
        });
        let weak = Rc::downgrade(self);
        self.view.connect_cut_clipboard(move |view| {
            view.stop_signal_emission_by_name("cut-clipboard");
            copy(&weak, true);
        });
        let weak = Rc::downgrade(self);
        self.view.connect_paste_clipboard(move |view| {
            view.stop_signal_emission_by_name("paste-clipboard");
            let weak = weak.clone();
            let clipboard = view.clipboard();
            glib::spawn_future_local(async move {
                let text = clipboard.read_text_future().await.ok().flatten();
                if let (Some(field), Some(text)) = (weak.upgrade(), text) {
                    // A formula copied whole comes without its sign.
                    let text = text.trim();
                    field.type_text(text.strip_prefix('=').unwrap_or(text));
                }
            });
        });
    }

    /// The text, with that of the tokens, and where each character of the
    /// field is in it, in bytes.
    fn content(&self) -> (String, Vec<usize>) {
        // In the order of the text, but for those that were deleted.
        let placed = self.placed.borrow();
        let mut placed = placed.iter();
        let (mut text, mut places) = (String::new(), Vec::new());
        let mut at = self.view.buffer().start_iter();
        while !at.is_end() {
            places.push(text.len());
            if let Some(anchor) = at.child_anchor() {
                if let Some(token) = placed.find(|token| token.anchor == anchor) {
                    text.push_str(&token.text);
                }
            } else {
                text.push(at.char());
            }
            at.forward_char();
        }
        places.push(text.len());
        (text, places)
    }

    /// The text of the formula, without the `=`.
    pub(crate) fn text(&self) -> String {
        self.content().0
    }

    /// Where the cursor and the other end of the selection are in the text.
    fn ends(&self, places: &[usize]) -> (usize, usize) {
        let buffer = self.view.buffer();
        let place = |mark: gtk::TextMark| {
            let at = usize::try_from(buffer.iter_at_mark(&mark).offset()).unwrap_or(0);
            places.get(at).or(places.last()).copied().unwrap_or(0)
        };
        (place(buffer.get_insert()), place(buffer.selection_bound()))
    }

    /// The part of the text that is selected, empty at the cursor.
    pub(crate) fn selected(&self) -> Range<usize> {
        let (cursor, bound) = self.ends(&self.content().1);
        cursor.min(bound)..cursor.max(bound)
    }

    /// The tokens of the text, whether they show or not.
    pub(crate) fn tokens(&self) -> Vec<Token> {
        self.read(&self.text())
    }

    fn read(&self, text: &str) -> Vec<Token> {
        let answers = self.answers.borrow();
        answers.as_ref().map_or_else(Vec::new, |a| (a.read)(text))
    }

    /// The reference that is selected whole.
    pub(crate) fn selected_reference(&self) -> Option<Token> {
        let selected = self.selected();
        let is = |token: &Token| {
            token.range == selected && matches!(token.stands, Stands::Reference(..))
        };
        self.tokens().into_iter().find(is)
    }

    /// Shows a text, with the cursor at a place of it, and forgets the steps of
    /// the one before.
    pub(crate) fn set_text(self: &Rc<Self>, text: &str) {
        let text = with_signs(text);
        *self.steps.borrow_mut() = vec![(text.clone(), text.len())];
        self.step.set(0);
        self.fill(&text, (text.len(), text.len()));
        self.tell();
    }

    /// Whether it shows no tokens.
    pub(crate) fn is_plain(&self) -> bool {
        self.plain.get()
    }

    /// Shows the formula as text, or with its tokens (NS-0730).
    pub(crate) fn set_plain(self: &Rc<Self>, plain: bool) {
        self.plain.set(plain);
        let (text, places) = self.content();
        let ends = self.ends(&places);
        self.fill(&text, ends);
    }

    /// Puts a text in place of a part of the formula, with the cursor after
    /// it. Where it is now.
    pub(crate) fn splice(self: &Rc<Self>, part: Range<usize>, new: &str) -> Range<usize> {
        let old = self.text();
        let before = with_signs(&[&old[..part.start], new].concat());
        let text = [&before, &old[part.end..]].concat();
        self.fill(&text, (before.len(), before.len()));
        self.keep_step();
        self.tell();
        part.start..before.len()
    }

    /// Selects a part of the formula.
    pub(crate) fn select(self: &Rc<Self>, part: Range<usize>) {
        let text = self.text();
        self.fill(&text, (part.end, part.start));
        self.tell();
    }

    /// Types at the cursor, in place of what is selected.
    pub(crate) fn type_text(self: &Rc<Self>, text: &str) {
        let buffer = self.view.buffer();
        buffer.begin_user_action();
        buffer.delete_selection(true, self.view.is_editable());
        buffer.insert_at_cursor(text);
        buffer.end_user_action();
    }

    /// Keeps what was typed as a step of its own.
    fn keep_step(&self) {
        let (text, places) = self.content();
        let cursor = self.ends(&places).0;
        let mut steps = self.steps.borrow_mut();
        steps.truncate(self.step.get() + 1);
        if steps.last().is_some_and(|(last, _)| *last == text) {
            return;
        }
        steps.push((text, cursor));
        if steps.len() > MOST_STEPS {
            steps.remove(0);
        }
        self.step.set(steps.len() - 1);
    }

    /// Goes a step back, or forward again. Whether there was one.
    pub(crate) fn undo(self: &Rc<Self>, back: bool) -> bool {
        let to = match back {
            true => self.step.get().checked_sub(1),
            false => Some(self.step.get() + 1),
        };
        let found = to.and_then(|to| Some((to, self.steps.borrow().get(to)?.clone())));
        let Some((to, (text, cursor))) = found else {
            return false;
        };
        self.step.set(to);
        self.fill(&text, (cursor, cursor));
        self.tell();
        true
    }

    /// Looks for the tokens once GTK is done with the key or the click.
    fn wait(self: &Rc<Self>) {
        if self.waiting.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(field) = weak.upgrade() {
                field.settle();
            }
        });
    }

    /// Makes tokens of what was typed, but for the name of a cell with the
    /// cursor still in it, and texts of the tokens that were changed (AC-8).
    pub(crate) fn settle(self: &Rc<Self>) {
        self.waiting.set(false);
        let (text, places) = self.content();
        let (cursor, bound) = self.ends(&places);
        let old = self.shown(&places);
        let written = with_signs(&text);
        let (text, cursor, bound) = if written == text {
            (text, cursor, bound)
        } else {
            let at = |place: usize| with_signs(&text[..place]).len();
            let ends = (at(cursor), at(bound));
            (written, ends.0, ends.1)
        };
        let kept = |token: &Token| {
            let typing = matches!(token.stands, Stands::Reference(..))
                && token.range.start < cursor
                && cursor <= token.range.end
                && cursor == bound;
            !typing || old.iter().any(|old| old == token)
        };
        let new: Vec<Token> = match self.plain.get() {
            true => Vec::new(),
            false => self.read(&text).into_iter().filter(kept).collect(),
        };
        if new != old || text != self.text() {
            self.fill_with(&text, (cursor, bound), new);
        }
        self.mark_selected();
        let now = (self.text(), self.selected());
        let moved = self.told.replace(now.clone()) != now;
        if let Some(answers) = &*self.answers.borrow() {
            (answers.settled)(moved);
        }
    }

    /// Shows the rest of a name in grey after the cursor, or nothing.
    pub(crate) fn show_rest(&self, rest: &str) {
        self.rest.set_visible(!rest.is_empty());
        self.rest.set_label(rest);
        if !rest.is_empty() {
            let at = self.view.cursor_locations(None).0;
            self.view.move_overlay(&self.rest, at.x(), at.y());
        }
    }

    /// The tokens that show.
    #[cfg(test)]
    pub(crate) fn placed_tokens(&self) -> Vec<Token> {
        self.shown(&self.content().1)
    }

    /// The tokens that show, each at its place in the text.
    fn shown(&self, places: &[usize]) -> Vec<Token> {
        let placed = self.placed.borrow();
        let live = placed.iter().filter(|token| !token.anchor.is_deleted());
        let mut shown: Vec<Token> = live
            .map(|placed| {
                let start = self.place_of(&placed.anchor, places);
                Token {
                    range: start..start + placed.text.len(),
                    ..placed.token.clone()
                }
            })
            .collect();
        shown.sort_by_key(|token| token.range.start);
        shown
    }

    /// Shows a text with all its tokens, and the cursor and the other end of
    /// the selection at two places of it.
    fn fill(self: &Rc<Self>, text: &str, ends: (usize, usize)) {
        let tokens = match self.plain.get() {
            true => Vec::new(),
            false => self.read(text),
        };
        self.fill_with(text, ends, tokens);
        self.mark_selected();
    }

    fn fill_with(self: &Rc<Self>, text: &str, ends: (usize, usize), tokens: Vec<Token>) {
        let buffer = self.view.buffer();
        self.filling.set(true);
        buffer.set_text("");
        self.placed.borrow_mut().clear();
        let mut from = 0;
        for token in tokens {
            buffer.insert(&mut buffer.end_iter(), &text[from..token.range.start]);
            from = token.range.end;
            let anchor = buffer.create_child_anchor(&mut buffer.end_iter());
            let widget = self.token(&anchor, &token);
            self.view.add_child_at_anchor(&widget, &anchor);
            self.placed.borrow_mut().push(Placed {
                anchor,
                text: text[token.range.clone()].to_owned(),
                token,
                widget,
            });
        }
        buffer.insert(&mut buffer.end_iter(), &text[from..]);
        let places = self.content().1;
        let at = |place: usize| {
            let at = places.iter().position(|p| *p >= place);
            buffer.iter_at_offset(at.and_then(|at| i32::try_from(at).ok()).unwrap_or(-1))
        };
        buffer.select_range(&at(ends.0), &at(ends.1));
        self.filling.set(false);
        self.raise_text();
    }

    /// Puts the text at half the height of the tokens, whose foot GTK puts on
    /// its line.
    fn raise_text(&self) {
        let buffer = self.view.buffer();
        let placed = self.placed.borrow();
        let Some(token) = placed.first() else {
            return;
        };
        let high = token.widget.measure(gtk::Orientation::Vertical, -1).1 * gtk::pango::SCALE;
        let metrics = self.view.pango_context().metrics(None, None);
        let rise = (high - metrics.ascent() + metrics.descent()) / 2;
        let table = buffer.tag_table();
        let tag = table.lookup("raised").or_else(|| {
            let tag = gtk::TextTag::builder().name("raised").build();
            table.add(&tag).then_some(tag)
        });
        let Some(tag) = tag else { return };
        tag.set_rise(rise);
        let mut from = buffer.start_iter();
        for token in placed.iter().filter(|token| !token.anchor.is_deleted()) {
            let mut to = buffer.iter_at_child_anchor(&token.anchor);
            buffer.apply_tag(&tag, &from, &to);
            to.forward_char();
            from = to;
        }
        buffer.apply_tag(&tag, &from, &buffer.end_iter());
    }

    /// Shows which tokens are selected: GTK does not draw it over them.
    fn mark_selected(&self) {
        let places = self.content().1;
        let (cursor, bound) = self.ends(&places);
        let selected = cursor.min(bound)..cursor.max(bound);
        let placed = self.placed.borrow();
        // What is typed over a token takes it out before the text is settled.
        for placed in placed.iter().filter(|token| !token.anchor.is_deleted()) {
            let start = self.place_of(&placed.anchor, &places);
            let inside = selected.start <= start && start + placed.text.len() <= selected.end;
            if inside && !selected.is_empty() {
                placed.widget.add_css_class("selected");
            } else {
                placed.widget.remove_css_class("selected");
            }
        }
    }

    /// Where a token is in the text, by the places of its characters.
    fn place_of(&self, anchor: &gtk::TextChildAnchor, places: &[usize]) -> usize {
        let at = self.view.buffer().iter_at_child_anchor(anchor).offset();
        let at = usize::try_from(at).unwrap_or(0);
        places.get(at).copied().unwrap_or(0)
    }

    /// The widget of a token: a press selects it, and one on its arrow opens
    /// its menu too.
    fn token(self: &Rc<Self>, anchor: &gtk::TextChildAnchor, token: &Token) -> gtk::Box {
        let widget = gtk::Box::builder()
            .css_classes(["formula-token"])
            .cursor(&gdk::Cursor::from_name("default", None).expect("a cursor of GTK"))
            .build();
        if let Stands::Reference(_, color) = &token.stands {
            widget.add_css_class(&format!("color{}", color % COLORS.len()));
        }
        let mut opens = true;
        if let Stands::Blank {
            function: of,
            name,
            optional,
        } = &token.stands
        {
            widget.add_css_class("blank");
            if *optional {
                widget.add_css_class("optional");
            }
            let of = function(of);
            let about = of
                .map(|of| about(of, name))
                .filter(|about| !about.is_empty());
            widget.set_tooltip_text(about.as_deref());
            opens = of.is_some_and(|of| !of.choices(name).is_empty());
        }
        let label = gtk::Label::new(Some(&token.label));
        // The text around it gives a token the least width that it takes.
        if token.label.chars().count() > LONGEST {
            label.set_width_chars(LONGEST as i32);
            label.set_max_width_chars(LONGEST as i32);
            label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        }
        let arrow = gtk::Button::builder()
            .icon_name("pan-down-symbolic")
            .css_classes(["flat"])
            .focus_on_click(false)
            .can_focus(false)
            .build();
        crate::formatting::labelled(&arrow, &token.label);
        arrow.update_property(&[gtk::accessible::Property::HasPopup(true)]);
        arrow.set_visible(opens);
        widget.append(&label);
        widget.append(&arrow);
        let press = gtk::GestureClick::new();
        let (weak, at) = (Rc::downgrade(self), anchor.clone());
        press.connect_pressed(move |press, _, _, _| {
            press.set_state(gtk::EventSequenceState::Claimed);
            if let Some(field) = weak.upgrade() {
                field.select_token(&at);
            }
        });
        label.add_controller(press);
        let (weak, at) = (Rc::downgrade(self), anchor.clone());
        arrow.connect_clicked(move |_| {
            if let Some(field) = weak.upgrade() {
                field.select_token(&at);
                field.open_menu();
            }
        });
        widget
    }

    fn select_token(self: &Rc<Self>, anchor: &gtk::TextChildAnchor) {
        if anchor.is_deleted() {
            return;
        }
        let buffer = self.view.buffer();
        let start = buffer.iter_at_child_anchor(anchor);
        let mut end = start;
        end.forward_char();
        buffer.select_range(&end, &start);
        self.view.grab_focus();
        self.settle();
    }

    /// Opens the menu of the token that is selected. Whether there is one.
    pub(crate) fn open_menu(self: &Rc<Self>) -> bool {
        let selected = self.selected();
        let places = self.content().1;
        let shown = self.shown(&places);
        let Some(token) = shown.iter().find(|token| token.range == selected) else {
            return false;
        };
        let popover = self.answers.borrow().as_ref().and_then(|a| (a.menu)(token));
        let at = {
            let placed = self.placed.borrow();
            let start = |placed: &&Placed| self.place_of(&placed.anchor, &places);
            let is = |placed: &&Placed| start(placed) == token.range.start;
            placed.iter().find(is).map(|placed| placed.widget.clone())
        };
        let (Some(popover), Some(at)) = (popover, at) else {
            return false;
        };
        crate::pattern_field::open(&self.view.downgrade(), &at, &popover);
        true
    }

    /// The width that shows the formula in the lines that it has, in pixels.
    pub(crate) fn width(&self) -> i32 {
        let placed = self.placed.borrow();
        let mut placed = placed.iter();
        let (mut widest, mut line, mut text) = (0, 0, String::new());
        let buffer = self.view.buffer();
        let measure = |text: &mut String| {
            let layout = self.view.create_pango_layout(Some(&std::mem::take(text)));
            layout.pixel_size().0
        };
        let mut at = buffer.start_iter();
        while !at.is_end() {
            if let Some(anchor) = at.child_anchor() {
                line += measure(&mut text);
                if let Some(token) = placed.find(|token| token.anchor == anchor) {
                    line += token.widget.measure(gtk::Orientation::Horizontal, -1).1;
                }
            } else if at.char() == '\n' {
                line += measure(&mut text);
                widest = widest.max(line);
                line = 0;
            } else {
                text.push(at.char());
            }
            at.forward_char();
        }
        line += measure(&mut text);
        if self.rest.get_visible() {
            line += self.rest.measure(gtk::Orientation::Horizontal, -1).1;
        }
        widest.max(line) + SLACK
    }
}

/// The room for the cursor after the text, in pixels.
const SLACK: i32 = 12;

/// How the field and its tokens look.
pub(crate) fn css() -> String {
    let mut css = String::from(
        "
.formula-editor {
  padding: 5px;
  border-radius: 12px;
  background-color: var(--popover-bg-color);
  color: var(--popover-fg-color);
  box-shadow: 0 1px 5px 1px rgba(0, 0, 0, 0.12), 0 0 0 1px rgba(0, 0, 0, 0.05);
}
.formula-field, .formula-field text { background: none; }
.formula-token {
  padding: 0 0 0 7px;
  margin: 1px 2px;
  font-weight: bold;
  border-radius: 9px;
  background-color: color-mix(in srgb, currentColor 10%, transparent);
}
.formula-token button { padding: 5px 7px; min-width: 0; min-height: 0; }
.formula-token.blank { font-weight: normal; padding-right: 7px; }
.formula-token.blank label { min-height: 26px; }
.formula-token.blank.optional label { opacity: var(--dim-opacity); }
.suggestions {
  padding: 3px;
  border-radius: 9px;
  background-color: var(--popover-bg-color);
  color: var(--popover-fg-color);
  box-shadow: 0 1px 5px 1px rgba(0, 0, 0, 0.12), 0 0 0 1px rgba(0, 0, 0, 0.05);
}
.suggestions button { padding: 3px 9px; min-height: 0; }
.suggestions button.marked {
  background-color: var(--accent-bg-color);
  color: var(--accent-fg-color);
}
.formula-token.selected { box-shadow: inset 0 0 0 2px var(--accent-color); }
",
    );
    for (i, (r, g, b)) in COLORS.iter().enumerate() {
        css += &format!(
            ".formula-token.color{i} {{ background-color: rgba({r}, {g}, {b}, 0.22); }}\n"
        );
    }
    css
}

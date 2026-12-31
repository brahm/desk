// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Actions in an order that nobody thought of, for the tests of the apps:
//! after them, Undo goes back to the start, Redo to the end, and the document
//! draws the same pages from its file (B-307).

use desk_model::chart::ChartKind;
use desk_model::{
    Anchor, CaseChange, CharAttrs, Combine, ConnectionKind, Distribution, Document, Equation,
    Layer, LineSpacing, NodeId, Object, ObjectAlignment, ObjectKind, ObjectShadow, ParaAttrs,
    Picture, Query, Rgba, ShadowKind, Shape,
};
use gtk::gdk;
use gtk::gdk::ModifierType as Keys;
use gtk::prelude::*;

use super::TextEditor;
use super::fields::FieldKind;
use super::object_inserts::NewShape;
use super::points::PointChange;
use super::typing::BreakKind;
use crate::text_nav::{Selection, Spot};
use crate::view::DocumentView;

/// How many documents a run takes, and how many actions each gets.
/// `DESK_RANDOM=100-400` in the environment takes other documents.
const DOCUMENTS: std::ops::RangeInclusive<u64> = 1..=12;
const ACTIONS: usize = 80;

/// The size of the drawing of a page that is compared, in pixels, and how
/// many of them may differ: a file keeps a place to a part of a point.
const DRAWN: u32 = 700;
const FEW: usize = 40;

/// Numbers that look random and are the same at each run (xorshift).
struct Random(u64);

impl Random {
    /// A number under `end`.
    fn under(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end
    }

    fn one<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.under(of.len())].clone()
    }

    fn once_in(&mut self, times: usize) -> bool {
        self.under(times) == 0
    }
}

/// What was done to a document, told when a check of it fails.
struct Done {
    seed: u64,
    actions: Vec<&'static str>,
}

impl Drop for Done {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("document {} failed after {:?}", self.seed, self.actions);
        }
    }
}

type Act = fn(&TextEditor, &mut Random);

/// The actions, by the name that a failure tells. One that is here twice is
/// drawn twice as often.
const ACTS: &[(&str, Act)] = &[
    ("insert a shape", insert_shape),
    ("insert a shape", insert_shape),
    ("insert a shape", insert_shape),
    ("insert an image", |e, _| {
        e.insert_picture_at(picture(), None)
    }),
    ("insert a gallery", |e, r| {
        e.insert_gallery();
        if r.once_in(2) {
            e.add_gallery_pictures(vec![picture(), picture()]);
        }
    }),
    ("insert a table", |e, _| e.insert_table()),
    ("insert a chart", |e, _| e.insert_chart(ChartKind::Column)),
    ("insert an equation", |e, _| {
        e.insert_equation(Equation::from_mathml(
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mfrac><mi>a</mi><mi>b</mi></mfrac></math>",
        ));
    }),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("press and drag", press_and_drag),
    ("select all objects", |e, _| {
        e.leave_story(None);
        e.select_all_objects();
    }),
    ("group", |e, _| e.group_objects()),
    ("ungroup", |e, _| e.ungroup_objects()),
    ("duplicate", |e, _| e.duplicate_objects()),
    ("copy", |e, _| {
        e.copy_objects();
    }),
    ("paste", |e, _| {
        e.paste_objects(true);
    }),
    ("delete objects", |e, _| e.delete_objects()),
    ("order", |e, r| {
        e.layer_objects(r.one(&[Layer::Front, Layer::Forward, Layer::Backward, Layer::Back]));
    }),
    ("align", |e, r| {
        e.align_objects(r.one(&[
            ObjectAlignment::Left,
            ObjectAlignment::Middle,
            ObjectAlignment::Bottom,
        ]));
    }),
    ("distribute", |e, r| {
        e.distribute_objects(r.one(&[Distribution::Evenly, Distribution::Horizontally]));
    }),
    ("flip", |e, r| e.flip_objects(r.once_in(2))),
    ("lock", |e, r| e.lock_objects(r.once_in(3))),
    ("move with the text", |e, r| {
        e.set_move_with_text(r.once_in(2))
    }),
    ("in the line of the text", |e, r| {
        e.set_objects_inline(r.once_in(2))
    }),
    ("combine shapes", |e, r| {
        e.combine_shapes(r.one(&[
            Combine::Unite,
            Combine::Intersect,
            Combine::Subtract,
            Combine::Exclude,
        ]));
    }),
    ("break apart", |e, _| e.break_apart_shapes()),
    ("make editable", |e, _| {
        e.make_editable();
    }),
    ("change points", |e, r| {
        e.change_points(r.one(&[
            PointChange::Sharp,
            PointChange::Smooth,
            PointChange::Bezier,
            PointChange::Delete,
            PointChange::Join,
            PointChange::Split,
            PointChange::Close,
        ]));
    }),
    ("pen", |e, _| e.start_pen()),
    ("edit the mask", |e, _| {
        e.edit_mask();
    }),
    ("mask with a star", |e, _| e.mask_picture(NewShape::Star)),
    ("take the mask off", |e, _| e.unmask_picture()),
    ("size the image in its mask", |e, r| {
        e.scale_masked_picture(100.0 + r.under(200) as f64);
    }),
    ("place the image of a gallery", |e, _| {
        e.place_gallery_image();
    }),
    ("size the image of a gallery", |e, r| {
        e.scale_gallery_image(r.under(300) as f64);
    }),
    ("adjust an image", |e, r| {
        let exposure = r.under(100) as i8;
        e.adjust_image("exposure", |to| to.exposure = exposure);
    }),
    ("Instant Alpha", |e, _| {
        e.start_instant_alpha();
    }),
    ("end the mode", |e, _| e.finish_mode()),
    ("change the connection line", |e, r| {
        e.set_connection_kind(r.one(&[
            ConnectionKind::Straight,
            ConnectionKind::Curved,
            ConnectionKind::Corner { down: true },
        ]));
        e.set_connection_offset(true, 5.0);
    }),
    ("reset the handles", |e, _| e.reset_text_and_handles()),
    ("curve or straighten", |e, r| e.reshape_path(r.once_in(2))),
    ("title or caption", |e, r| {
        e.show_captions(r.once_in(2), !r.once_in(3))
    }),
    ("shadow", |e, r| {
        let kind = r.one(&[
            ShadowKind::Drop,
            ShadowKind::CONTACT,
            ShadowKind::Curved { curvature: -12 },
        ]);
        e.style_objects("Shadow", |style, _| {
            style.shadow = Some(ObjectShadow::of_kind(kind));
        });
    }),
    ("start a thread", |e, _| {
        // Only pages have threads.
        let document = e.document();
        if document.sheets().is_none() && document.slides().is_none() {
            e.start_thread();
            e.add_linked_text_box();
        }
    }),
    ("leave the thread", |e, _| e.remove_from_thread()),
    ("rotate", rotate),
    ("cells", |e, r| match r.under(4) {
        0 => e.add_rows(r.once_in(2)),
        1 => e.add_cols(r.once_in(2)),
        2 => e.delete_rows(),
        _ => e.delete_cols(),
    }),
    ("type", type_text),
    ("type", type_text),
    ("format the text", |e, r| {
        let attrs = match r.under(2) {
            0 => CharAttrs {
                font_size: Some(desk_model::Length::from_points(8 + r.under(20) as i32)),
                ..CharAttrs::default()
            },
            _ => CharAttrs {
                color: Some(Rgba::rgb(200, 0, 0)),
                ..CharAttrs::default()
            },
        };
        e.set_character_attrs("Font Size", &attrs);
    }),
    ("write in an object", write_in_object),
    ("write in an object", write_in_object),
    ("select all", |e, _| {
        if e.story().is_some() {
            e.select_all();
        }
    }),
    ("make a list", |e, r| {
        crate::lists_pane::set_list(e, r.one(&["bullets", "numbers", "tiered", "none"]));
    }),
    ("move the items of a list", |e, r| {
        e.change_list_level(r.one(&[1, 1, -1]), r.once_in(2));
    }),
    ("align the text", |e, r| {
        e.align(r.one(&["left", "center", "right", "justify"]))
    }),
    ("indent", |e, r| e.indent(r.once_in(3))),
    ("vertical text", |e, r| e.set_vertical_text(!r.once_in(3))),
    ("columns", |e, r| e.set_column_count(1 + r.under(3) as u8)),
    ("reverse the columns", |e, _| {
        if e.can_reverse_columns() {
            e.reverse_columns();
        }
    }),
    ("change the case", |e, r| {
        e.change_case(r.one(&[
            CaseChange::Upper,
            CaseChange::Capitalize,
            CaseChange::FullWidth,
            CaseChange::HalfWidth,
        ]));
    }),
    ("copy the style", |e, _| e.copy_style()),
    ("paste the style", |e, _| e.paste_style()),
    ("give a paragraph style", |e, r| {
        let styles = e.paragraph_styles();
        if !styles.is_empty() {
            e.apply_style(r.one(&styles).0, r.once_in(2));
        }
    }),
    ("give a character style", |e, r| {
        let styles = e.character_styles();
        if !styles.is_empty() {
            e.set_character_style((!r.once_in(4)).then(|| r.one(&styles).0));
        }
    }),
    ("link", |e, r| {
        e.set_link(r.one(&["https://www.gnome.org", "mailto:ana@example.org", ""]));
    }),
    ("insert a field", |e, r| {
        if !e.has_selected_objects() || e.story().is_some() {
            e.insert_field(e.new_field(r.one(&[FieldKind::PageNumber, FieldKind::PageCount])));
        }
    }),
    ("insert a break", |e, r| {
        if e.story().is_some() {
            e.insert_break(BreakKind::Column);
        } else if !e.has_selected_objects() && super::placement::has_text(&e.document()) {
            e.insert_break(r.one(&[BreakKind::Page, BreakKind::Column, BreakKind::Layout]));
        }
    }),
    ("replace all", |e, r| {
        let query = Query {
            text: r.one(&["a", "text", "abc "]).to_owned(),
            match_case: r.once_in(2),
            whole_words: false,
        };
        e.replace_all(&query, r.one(&["e", "", "two words"]));
    }),
    ("comment", |e, r| {
        if let Some(target) = e.comment_target() {
            e.add_comment_on(target, "Ana", r.one(&["Why?", "Yes.\nNo."]));
        }
    }),
    ("phonetic guide", |e, _| {
        e.set_phonetic_guide("\u{3088}\u{307f}", false);
    }),
    ("look of the paragraph", |e, r| {
        let attrs = match r.under(3) {
            0 => ParaAttrs {
                line_spacing: Some(LineSpacing::Multiple {
                    percent: r.one(&[80, 150, 200]),
                }),
                ..ParaAttrs::default()
            },
            1 => ParaAttrs {
                background: Some(Some(Rgba::rgb(250, 240, 180))),
                ..ParaAttrs::default()
            },
            _ => ParaAttrs {
                space_before: Some(desk_model::Length::from_points(r.under(20) as i32)),
                first_line_indent: Some(desk_model::Length::from_points(r.under(30) as i32)),
                ..ParaAttrs::default()
            },
        };
        e.set_paragraph_attrs("Paragraph", &attrs);
    }),
    ("select text", |e, r| {
        if e.story().is_none() {
            let body = e
                .document()
                .body()
                .iter()
                .map(|p| p.text())
                .collect::<Vec<_>>();
            if !body.is_empty() {
                let mut spot = || {
                    let paragraph = r.under(body.len());
                    let places = body[paragraph].char_indices().map(|(at, _)| at);
                    let places: Vec<_> = places.chain([body[paragraph].len()]).collect();
                    Spot::new(paragraph, r.one(&places))
                };
                let (anchor, focus) = (spot(), spot());
                e.select(Selection { anchor, focus });
            }
        }
    }),
    ("delete text", |e, r| {
        if !e.has_selected_objects() {
            e.delete(r.once_in(2), r.once_in(2));
        }
    }),
    ("leave the text", |e, _| e.leave_story(None)),
    ("undo", |e, _| e.undo()),
    ("redo", |e, _| e.redo()),
    ("press a key", |e, r| {
        let key = r.one(&[
            gdk::Key::Tab,
            gdk::Key::Return,
            gdk::Key::Escape,
            gdk::Key::Left,
            gdk::Key::Delete,
            gdk::Key::Down,
        ]);
        let keys = held(r);
        if !(e.pen_key(key) || e.points_key(key, keys)) && e.story().is_none() {
            e.object_key(key, keys);
        }
    }),
];

fn insert_shape(editor: &TextEditor, random: &mut Random) {
    editor.insert_shape(random.one(&[
        NewShape::Rectangle,
        NewShape::RoundedRectangle,
        NewShape::Ellipse,
        NewShape::Star,
        NewShape::Callout,
        NewShape::QuoteBubble,
        NewShape::Line,
        NewShape::ArrowLine { both: true },
        NewShape::TextBox,
        NewShape::Connection(ConnectionKind::Curved),
        NewShape::Connection(ConnectionKind::Straight),
        NewShape::Polygon,
        NewShape::Arrow,
    ]));
}

/// Puts the cursor in the text of a shape or a text box.
fn write_in_object(editor: &TextEditor, random: &mut Random) {
    let document = editor.document();
    let with_text = |o: &&Object| o.text_box().is_some() && !o.locked;
    let ids: Vec<NodeId> = (document.objects().iter().filter(with_text))
        .map(|o| o.id)
        .collect();
    if !ids.is_empty() {
        let page = editor.view.current_page().unwrap_or(0);
        editor.edit_text_box(random.one(&ids), page, None);
    }
}

fn type_text(editor: &TextEditor, random: &mut Random) {
    if !editor.has_selected_objects() || editor.story().is_some() {
        editor.replace_selection(
            "Typing",
            random.one(&["abc ", "a longer text\n", "é", "1. first\n"]),
        );
    }
}

/// Turns an object that the Arrange tab lets turn.
fn rotate(editor: &TextEditor, random: &mut Random) {
    let turn = random.under(36_000) as i32;
    editor.set_object("Rotate", |object| {
        let line = matches!(object.kind, ObjectKind::Shape(Shape::Connection(_)));
        if !line && object.anchor != desk_model::Anchor::InText {
            object.rotation = turn;
        }
    });
}

/// The keys held during a press.
fn held(random: &mut Random) -> Keys {
    random.one(&[
        Keys::empty(),
        Keys::empty(),
        Keys::empty(),
        Keys::SHIFT_MASK,
        Keys::CONTROL_MASK,
        Keys::ALT_MASK,
    ])
}

/// An image that is red on one side and blue on the other.
fn picture() -> Picture {
    let row = [[230u8, 30, 30], [30, 30, 230]].map(|color| color.repeat(20));
    let pixels = gtk::gdk_pixbuf::Pixbuf::from_bytes(
        &gtk::glib::Bytes::from_owned(row.concat().repeat(30)),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        40,
        30,
        120,
    );
    Picture::from_png(pixels.save_to_bufferv("png", &[]).unwrap()).unwrap()
}

/// Presses at an object, or anywhere, once or twice, and mostly drags from
/// there; what a drag meets on its way, such as Undo, comes too.
fn press_and_drag(editor: &TextEditor, random: &mut Random) {
    let ids: Vec<NodeId> = editor.document().objects().iter().map(|o| o.id).collect();
    let object = (!ids.is_empty() && !random.once_in(6)).then(|| random.one(&ids));
    let bounds = object.and_then(|id| {
        let state = editor.state.borrow();
        super::objects::find(&state.layout, id).map(|(_, placed)| placed.bounds())
    });
    let (x, y) = match bounds {
        Some((left, top, right, bottom)) => (
            left + (right - left) * random.one(&[0.0, 0.3, 0.5, 1.0]),
            top + (bottom - top) * random.one(&[0.0, 0.5, 0.7, 1.0]),
        ),
        None => (random.under(500) as f32, random.under(600) as f32),
    };
    let page = editor.view.current_page().unwrap_or(0);
    let Some((x, y)) = editor.view.to_area(page, x.into(), y.into()) else {
        return;
    };
    let mut far = || random.under(300) as f64 - 150.0;
    let (dx, dy) = (far(), far());
    let keys = held(random);
    press(editor, 1, x, y, keys);
    if random.once_in(4) {
        release(editor);
        press(editor, 2, x, y, keys);
    }
    if !random.once_in(3) {
        drag(editor, (x, y), (dx / 2.0, dy / 2.0), keys);
        if random.once_in(12) {
            editor.undo();
        }
        if random.once_in(12) {
            editor.object_key(gdk::Key::Delete, Keys::empty());
        }
        drag(editor, (x, y), (dx, dy), keys);
    }
    release(editor);
}

/// What a press on the canvas asks, in the order it asks it.
fn press(editor: &TextEditor, presses: i32, x: f64, y: f64, keys: Keys) {
    let _ = editor.press_alpha(x, y)
        || editor.press_pen(presses, x, y)
        || editor.press_mask(presses, x, y)
        || editor.press_placing(presses, x, y)
        || (editor.editing_points() && editor.press_points(presses, x, y, keys))
        || editor.press_thread(x, y)
        || editor.press_object(presses, x, y, keys);
}

fn drag(editor: &TextEditor, (x, y): (f64, f64), (dx, dy): (f64, f64), keys: Keys) {
    let (to_x, to_y) = (x + dx, y + dy);
    if editor.drag_shape_control(to_x, to_y)
        || editor.drag_alpha(dx, dy)
        || editor.drag_pen(dx, dy)
        || editor.drag_points(to_x, to_y)
        || editor.drag_mask(to_x, to_y, keys)
        || editor.drag_placing(to_x, to_y)
        || editor.drag_connection(to_x, to_y)
        || editor.drag_marquee(to_x, to_y, keys.contains(Keys::ALT_MASK))
    {
        return;
    }
    if editor.dragging_objects() {
        editor.drag_objects(to_x, to_y, keys);
    }
}

fn release(editor: &TextEditor) {
    editor.end_object_drag();
    editor.end_marquee();
    editor.end_points_drag();
    editor.end_mask_drag();
    editor.end_placing_drag();
    editor.end_pen_drag();
    editor.end_alpha_drag();
    editor.end_control_drag();
    editor.end_connection_drag();
}

/// The documents of this run, by number.
fn documents() -> std::ops::RangeInclusive<u64> {
    let asked = std::env::var("DESK_RANDOM").ok();
    let range = asked.map(|asked| {
        let (from, to) = asked.split_once('-').expect("DESK_RANDOM=100-400");
        from.parse().expect("a number")..=to.parse().expect("a number")
    });
    range.unwrap_or(DOCUMENTS)
}

/// Does actions at random on documents that `new` makes, and checks that Undo
/// leads to the start and Redo to the end, and that the document that
/// `reopen` saves and opens draws the same pages. Nothing when there is no
/// display to start GTK on.
///
/// # Panics
///
/// When a check fails, after it tells the actions.
pub fn act_at_random(new: impl Fn(u64) -> Document, reopen: impl Fn(&Document) -> Document) {
    if gtk::init().is_err() {
        return;
    }
    for seed in documents() {
        let mut done = Done {
            seed,
            actions: Vec::new(),
        };
        let view = DocumentView::new();
        let editor = TextEditor::new(&view, new(seed));
        // The view knows its size once a window shows it.
        let window = gtk::Window::builder()
            .default_width(900)
            .default_height(700)
            .child(view.widget())
            .build();
        window.present();
        while gtk::glib::MainContext::default().iteration(false) {}
        let start = editor.document();
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..ACTIONS {
            let (name, act) = random.one(ACTS);
            done.actions.push(name);
            act(&editor, &mut random);
            // The window asks for these at each change.
            let mut state = crate::commands::State::default();
            editor.selected_object_state(&mut state);
            editor.points_state(&mut state);
            let _ = (editor.object_info(), editor.format());
        }
        editor.finish_mode();
        editor.leave_story(None);
        let end = editor.document();
        let in_text = |id: &NodeId| {
            let object = end.objects().get(*id);
            object.is_some_and(|object| object.anchor == Anchor::InText)
        };
        assert!(
            end.object_marks().keys().all(in_text) && end.story_object_marks().keys().all(in_text),
            "a mark in the text without its object"
        );
        let mut steps = 0;
        while editor.can_undo() {
            editor.undo();
            steps += 1;
            assert!(steps < ACTIONS * 20, "Undo has no end");
        }
        assert!(same(&editor.document(), &start), "Undo to the start");
        for _ in 0..steps {
            editor.redo();
        }
        assert!(same(&editor.document(), &end), "Redo to the end");
        window.destroy();
        let opened = TextEditor::new(&DocumentView::new(), reopen(&end)).document();
        let (pages, opened) = (drawn(&end), drawn(&opened));
        assert_eq!(pages.len(), opened.len(), "the pages of the file");
        for (page, (one, other)) in pages.iter().zip(&opened).enumerate() {
            let far = one.differs(other);
            if far > FEW {
                let [one, other] = [("edited", one), ("opened", other)].map(|(name, drawing)| {
                    let path = std::env::temp_dir().join(format!("desk-{seed}-{page}-{name}.png"));
                    drawing.0.savev(&path, "png", &[]).unwrap();
                    path.display().to_string()
                });
                panic!("page {page} of the file: {far} pixels differ, {one} and {other}");
            }
        }
    }
}

/// Whether two documents have the same text and the same objects; a shape
/// whose text is empty is one with none.
fn same(one: &Document, other: &Document) -> bool {
    let objects = |document: &Document| -> Vec<Object> {
        let mut objects: Vec<Object> = document.objects().iter().cloned().collect();
        for object in &mut objects {
            object.text = object.text.take().filter(|text| {
                text.paragraphs
                    .iter()
                    .any(|paragraph| !paragraph.is_empty())
            });
        }
        objects
    };
    one.body() == other.body() && objects(one) == objects(other)
}

/// A drawing of a page.
struct Drawing(gtk::gdk_pixbuf::Pixbuf);

impl Drawing {
    /// How many pixels are far from those of another; all of them when the
    /// pages have other sizes.
    fn differs(&self, other: &Self) -> usize {
        let size = |drawing: &Self| {
            (
                drawing.0.width(),
                drawing.0.height(),
                drawing.0.n_channels(),
            )
        };
        if size(self) != size(other) {
            return usize::MAX;
        }
        let channels = self.0.n_channels() as usize;
        let (one, other) = (self.0.read_pixel_bytes(), other.0.read_pixel_bytes());
        let pixels = one.chunks(channels).zip(other.chunks(channels));
        let far = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 90);
        pixels.filter(far).count()
    }
}

fn drawn(document: &Document) -> Vec<Drawing> {
    let mut painter = desk_render::Painter::new().unwrap();
    let pages = desk_render::DisplayList::pages(&crate::lay_out(document));
    let mut draw = |page| {
        let png = painter.thumbnail_png(page, DRAWN).unwrap();
        let bytes = gtk::gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from_owned(png));
        gtk::gdk_pixbuf::Pixbuf::from_stream(&bytes, gtk::gio::Cancellable::NONE).unwrap()
    };
    pages.iter().map(|page| Drawing(draw(page))).collect()
}

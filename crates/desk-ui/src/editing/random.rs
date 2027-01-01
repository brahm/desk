// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Actions in an order that nobody thought of, for the tests of the apps:
//! after them, Undo goes back to the start, Redo to the end, and the document
//! draws the same pages from its file (B-307).

use desk_model::chart::{ErrorAmount, ErrorBars, LabelPosition, Symbol, TrendKind, Trendline};
use desk_model::table::{
    Axis, Border, BorderSet, Condition, FillDirection, Format, Num, Operand, Paste, Rule, RuleKind,
    RuleStyle, Split, TableKind,
};
use desk_model::{
    Anchor, CaseChange, CharAttrs, ChartField, Combine, ConnectionKind, Distribution, Document,
    Equation, Layer, LineSpacing, NodeId, Object, ObjectAlignment, ObjectKind, ObjectShadow,
    ParaAttrs, Picture, Query, Rgba, ShadowKind, Shape,
};
use gtk::gdk;
use gtk::gdk::ModifierType as Keys;
use gtk::prelude::*;

use super::TextEditor;
use super::fields::FieldKind;
use super::object_inserts::NewShape;
use super::points::PointChange;
use super::typing::BreakKind;
use crate::chart_types::{ChartType, Form};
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
    ("insert a table", |e, r| {
        let kinds = [TableKind::Headers, TableKind::Sums, TableKind::Checklist];
        e.insert_table_of(None, Some(r.one(&kinds)));
    }),
    ("insert a table", |e, _| e.insert_table()),
    ("insert a chart", insert_chart),
    ("insert a chart", insert_chart),
    // More on tables and charts, whose actions need one selected.
    ("in a table", in_a_table),
    ("in a table", in_a_table),
    ("in a table", in_a_table),
    ("in a table", in_a_table),
    ("in a table", in_a_table),
    ("in a table", in_a_table),
    ("in a chart", in_a_chart),
    ("in a chart", in_a_chart),
    ("in a chart", in_a_chart),
    ("in a chart", in_a_chart),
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

/// Inserts a chart of any type, of the cells selected when there are some.
fn insert_chart(editor: &TextEditor, random: &mut Random) {
    let forms = [Form::Flat, Form::Flat, Form::Deep, Form::Interactive];
    let types: Vec<_> = ChartType::all(random.one(&forms)).collect();
    editor.insert_chart_of(random.one(&types), None);
}

/// One of the objects of a kind, selected.
fn select_one(editor: &TextEditor, random: &mut Random, kind: fn(&ObjectKind) -> bool) -> bool {
    let document = editor.document();
    let ids = document.objects().iter().filter(|o| kind(&o.kind));
    let ids: Vec<NodeId> = ids.map(|o| o.id).collect();
    if ids.is_empty() {
        return false;
    }
    editor.leave_story(None);
    editor.select_objects(vec![random.one(&ids)]);
    true
}

/// Selects cells of a table and does a few things to them, as a person does
/// one after the other.
fn in_a_table(editor: &TextEditor, random: &mut Random) {
    if !select_one(editor, random, |kind| matches!(kind, ObjectKind::Table(_))) {
        return;
    }
    let id = editor.selected_objects()[0];
    for _ in 0..1 + random.under(3) {
        let Some(table) = editor.table_of(id) else {
            return;
        };
        let mut cell = || {
            let row = random.under(table.rows() as usize) as u32;
            (row, random.under(table.cols() as usize) as u32)
        };
        let (anchor, focus) = (cell(), cell());
        editor.select_cell(id, anchor);
        if random.once_in(2) {
            editor.put_cells(super::tables::CellSelection { id, anchor, focus });
        }
        let act = random.under(CELL_ACTS.len());
        CELL_ACTS[act](editor, random);
        editor.close_cell_editor(random.once_in(2));
    }
}

/// What is done to the cells selected.
const CELL_ACTS: &[Act] = &[
    type_in_cells,
    type_in_cells,
    type_in_cells,
    |e, r| e.add_rows(r.once_in(2)),
    |e, r| e.add_cols(r.once_in(2)),
    |e, _| e.delete_rows(),
    |e, _| e.delete_cols(),
    |e, _| e.merge_cells(),
    |e, _| e.merge_cells(),
    |e, _| e.unmerge_cells(),
    |e, r| e.split_cell(r.one(&[Split::Rows, Split::Columns])),
    |e, r| e.sort_rows(r.once_in(2)),
    |e, r| {
        e.fill_cells(r.one(&[
            FillDirection::Right,
            FillDirection::Left,
            FillDirection::Down,
            FillDirection::Up,
        ]));
    },
    |e, r| e.fill_cells_from_beside(r.once_in(2)),
    |e, r| e.clear_cells(r.once_in(2)),
    |e, r| e.distribute_cells(r.once_in(2)),
    |e, r| e.set_cells_size(r.once_in(2), 10.0 + r.under(90) as f64),
    |e, r| e.fit_cells(r.once_in(2)),
    |e, _| e.toggle_cells_wrap(),
    |e, _| e.reverse_table(),
    |e, r| {
        let changed = r.under(3) as u32;
        let more = r.once_in(2);
        e.rearrange_table("Headers", |table, _| {
            // A number that the table has no room for is refused.
            let _ = match changed {
                0 => table.set_header_rows(u32::from(more)),
                1 => table.set_header_cols(u32::from(more)),
                _ => table.set_footer_rows(u32::from(more)),
            };
        });
    },
    |e, r| {
        let formats = [
            Format::Automatic,
            Format::Text,
            Format::Checkbox,
            Format::Rating,
        ];
        e.set_cell_format(r.one(&formats));
    },
    |e, r| {
        let fill = desk_model::Fill::Color(Rgba::rgb(250, 220, 180));
        e.set_cell_fill((!r.once_in(4)).then_some(fill));
    },
    |e, r| {
        let which = [
            BorderSet::All,
            BorderSet::Outside,
            BorderSet::Inside,
            BorderSet::Top,
        ];
        let border = Border::solid(500 * (1 + r.under(6) as u32), Rgba::rgb(200, 0, 0));
        let border = (!r.once_in(4)).then_some(border);
        e.change_cell_borders(r.one(&which), |_| border);
    },
    |e, _| {
        let rule = Rule {
            kind: RuleKind::Number,
            condition: Condition::Greater(Operand::Number(Num(3.0))),
            style: RuleStyle {
                fill: Some(Rgba::rgb(180, 230, 180)),
                ..RuleStyle::default()
            },
        };
        e.change_cell_rules(|rules| rules.push(rule.clone()), false);
    },
    |e, r| {
        let styles = e.table_styles();
        if !styles.is_empty() {
            e.apply_table_style(r.one(&styles).id, r.once_in(2));
        }
    },
    |e, _| {
        e.copy_cells();
    },
    |e, r| {
        e.paste_copied_cells(r.one(&[Paste::Whole, Paste::MatchStyle, Paste::Results]));
    },
    |e, r| e.insert_copied_cells(r.one(&[Axis::Rows, Axis::Columns])),
    |e, _| e.mark_for_move(),
    |e, _| e.move_marked_cells(),
    |e, _| e.paste_picture_in_cells(picture()),
    |e, r| e.quick_formula(r.one(&["SUM", "AVERAGE", "COUNTA"])),
    |e, r| {
        if r.once_in(3) {
            e.table_to_text();
        }
    },
    insert_chart,
    |e, r| {
        let key = r.one(&[
            gdk::Key::Tab,
            gdk::Key::Return,
            gdk::Key::Delete,
            gdk::Key::Down,
        ]);
        e.object_key(key, held(r));
    },
    |e, _| e.undo(),
    |e, _| e.redo(),
];

/// Types in the cell in focus: a text, a number, or a formula of cells near
/// it or in other tables.
fn type_in_cells(editor: &TextEditor, random: &mut Random) {
    let typed = [
        "abc",
        "12",
        "3.5",
        "25%",
        "2026-12-27",
        "TRUE",
        "=1+2",
        "=SUM(A2:B3)",
        "=A1&\"x\"",
        "=B2",
        "=SUM(A)",
        "=1/0",
        "=Table 1::B2",
        "=SUM(Table 2::A)",
        "=Table 1 2::A1&A1",
        "",
    ];
    editor.enter_in_cell(random.one(&typed));
}

/// Changes a chart in one of the ways of its tabs, its data or its parts.
fn in_a_chart(editor: &TextEditor, random: &mut Random) {
    if !select_one(editor, random, |kind| matches!(kind, ObjectKind::Chart(_))) {
        return;
    }
    for _ in 0..1 + random.under(3) {
        let act = random.under(CHART_ACTS.len());
        CHART_ACTS[act](editor, random);
    }
}

/// What is done to the chart selected.
const CHART_ACTS: &[Act] = &[
    |e, r| {
        let forms = [Form::Flat, Form::Deep, Form::Interactive];
        let types: Vec<_> = ChartType::all(r.one(&forms)).collect();
        e.give_chart_type(r.one(&types));
    },
    |e, r| {
        let styles = e.chart_styles();
        if !styles.is_empty() {
            e.apply_chart_style(&r.one(&styles).name);
        }
    },
    |e, r| {
        let (at, value) = (r.under(4), r.under(300) as f64 - 100.0);
        e.change_chart("Chart Data", |chart| match at {
            0 => chart.data.insert_row(1, "Added".to_owned()),
            1 => chart.data.insert_col(1, "Added".to_owned()),
            2 => chart.data.delete_col(0),
            _ => chart.data.set(0, 0, Some(value)),
        });
    },
    |e, _| {
        e.change_chart("Chart Data", |chart| {
            chart.series_in_rows = !chart.series_in_rows;
        });
    },
    |e, r| {
        let (title, legend) = (r.once_in(2), r.once_in(2));
        e.change_chart("Title", |chart| {
            chart.title = title.then(|| "A title".to_owned());
            chart.legend = legend;
        });
    },
    |e, r| {
        let (show, inside) = (r.once_in(2), r.once_in(2));
        e.change_chart("Value Labels", |chart| {
            for style in chart.styles_mut() {
                style.labels.show = show;
                if inside {
                    style.labels.position = LabelPosition::Middle;
                }
            }
        });
    },
    |e, r| {
        let amount = r.one(&[ErrorAmount::Fixed(Num(5.0)), ErrorAmount::StandardError]);
        let trend = r.one(&[
            TrendKind::Linear,
            TrendKind::Polynomial(2),
            TrendKind::Power,
        ]);
        e.change_chart("Error Bars", |chart| {
            let bars = chart.kind.has_error_bars() && !chart.three_d;
            let lines = chart.kind.has_trendlines() && !chart.three_d;
            for style in chart.styles_mut() {
                style.errors = bars.then(|| ErrorBars::new(amount.clone()));
                style.trend = lines.then(|| Trendline::new(trend));
            }
        });
    },
    |e, r| {
        let (curved, symbol) = (r.once_in(2), r.one(&[Symbol::None, Symbol::Circle]));
        e.change_chart("Data Symbol", |chart| {
            for style in chart.styles_mut() {
                style.curved = curved;
                style.symbol = symbol;
            }
        });
    },
    |e, r| {
        let (min, max) = (r.under(50) as f64 - 60.0, r.under(100) as f64 + 1.0);
        let steps = 1 + r.under(6) as u8;
        e.change_chart("Axis", |chart| {
            chart.value_axis.min = Some(Num(min));
            chart.value_axis.max = Some(Num(max));
            chart.value_axis.steps = Some(steps);
            chart.value_axis.minor_gridlines = steps.is_multiple_of(2);
        });
    },
    |e, r| {
        let (angle, name) = (r.one(&[0, 45, 90, -45]), r.once_in(2));
        e.change_chart("Axis", |chart| {
            chart.category_axis.label_angle = angle;
            chart.category_axis.title = name.then(|| "Years".to_owned());
        });
    },
    |e, r| {
        let (yaw, pitch) = (r.under(91) as i8 - 45, r.under(46) as i8);
        e.change_chart("Rotation", |chart| {
            chart.scene.yaw = yaw;
            chart.scene.pitch = pitch;
        });
    },
    |e, r| {
        let (rotation, explode) = (r.under(360) as u16, r.under(50) as u8);
        e.change_chart("Rotation Angle", |chart| {
            chart.pie.rotation = rotation;
            for style in chart.styles_mut() {
                style.explode = explode;
            }
        });
    },
    |e, r| {
        let (gap, corners) = (r.under(200) as u16, r.under(100) as u8);
        e.change_chart("Gap", |chart| {
            chart.set_gap = gap;
            chart.corner_radius = corners;
        });
    },
    |e, r| {
        e.go_into_chart();
        for _ in 0..r.under(6) {
            e.choose_next_part(r.once_in(4));
        }
        e.object_key(
            r.one(&[gdk::Key::Delete, gdk::Key::Escape, gdk::Key::Left]),
            held(r),
        );
    },
    |e, r| e.order_series(r.under(2), r.under(2)),
    |e, _| {
        e.edit_chart_references();
        e.plot_references(true);
        e.finish_chart_references();
    },
    |e, r| {
        let field = r.one(&[
            ChartField::Values(0),
            ChartField::Name(0),
            ChartField::Categories,
        ]);
        e.write_chart_field(field, r.one(&["A2:A4", "B1", "Table 1::B2:B3", ""]));
    },
    |e, _| e.undo(),
    |e, _| e.redo(),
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
        release(editor, (x, y), keys);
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
    release(editor, (x + dx, y + dy), keys);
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
    let copying = keys.contains(Keys::CONTROL_MASK);
    if editor.drag_bar(to_x, to_y, copying)
        || editor.drag_cells(dx, dy, copying)
        || editor.sweep_cells((x, y), (dx, dy))
        || editor.drag_slider(to_x, to_y)
        || editor.drag_scene(to_x, to_y)
        || editor.drag_shape_control(to_x, to_y)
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
    if editor.holds_click((dx, dy)) {
        return;
    }
    if editor.drag_slices(to_x, to_y) || editor.drag_legend(to_x, to_y) {
        return;
    }
    if editor.dragging_objects() {
        editor.drag_objects(to_x, to_y, keys);
    }
}

fn release(editor: &TextEditor, (x, y): (f64, f64), keys: Keys) {
    editor.end_cell_drag(x, y, keys.contains(Keys::CONTROL_MASK));
    editor.end_references_drag();
    editor.end_bar_drag();
    editor.end_slice_drag();
    editor.end_legend_drag();
    editor.end_slider_drag();
    editor.end_scene_drag();
    editor.end_click();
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
            assert!(marks_have_objects(&editor.document()));
            assert!(tables_fit(&editor.document()));
        }
        editor.finish_mode();
        editor.leave_story(None);
        let end = editor.document();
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

/// Whether the frame of each table is as wide as its columns.
fn tables_fit(document: &Document) -> bool {
    document.objects().iter().all(|object| match &object.kind {
        ObjectKind::Table(table) => {
            let columns = f64::from(table.total_width()) / 1000.0;
            (object.frame.width.to_pt() - columns).abs() < 0.01
        }
        _ => true,
    })
}

/// Whether each mark of an object in the text has its object.
fn marks_have_objects(document: &Document) -> bool {
    let in_text = |id: &NodeId| {
        let object = document.objects().get(*id);
        object.is_some_and(|object| object.anchor == Anchor::InText)
    };
    document.object_marks().keys().all(in_text) && document.story_object_marks().keys().all(in_text)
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

/// A drawing of a page, and the sides of the page in points.
struct Drawing(gtk::gdk_pixbuf::Pixbuf, [f32; 2]);

impl Drawing {
    /// How many pixels are far from those of another; all of them when the
    /// pages have other sizes.
    fn differs(&self, other: &Self) -> usize {
        // A side that a file keeps to a part of a point may round to another pixel.
        let near = |(a, b): (&f32, &f32)| (a - b).abs() < 0.05;
        if !self.1.iter().zip(&other.1).all(near) {
            return usize::MAX;
        }
        let channels = self.0.n_channels() as usize;
        let lines = (self.0.rowstride() as usize, other.0.rowstride() as usize);
        let (one, other) = (self.0.read_pixel_bytes(), other.0.read_pixel_bytes());
        let lines = one.chunks(lines.0).zip(other.chunks(lines.1));
        let pixels = lines.flat_map(|(a, b)| a.chunks(channels).zip(b.chunks(channels)));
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
    let sides = |page: &desk_render::DisplayList| [page.width, page.height];
    (pages.iter())
        .map(|page| Drawing(draw(page), sides(page)))
        .collect()
}

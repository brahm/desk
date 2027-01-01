// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The types of chart: 14 in 2D, 8 in 3D and 4 interactive (GRF-01). The
//! Chart button, the row Chart Type of the Chart tab and Insert > Chart offer
//! the same ones, drawn as a chart of each type looks.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use desk_layout::{ChartLayout, PlacedObject};
use desk_model::chart::{Chart, ChartData, ChartKind, ChartLook, draw};
use desk_model::table::{Locale, Num};
use desk_model::{ChartStyle, Frame, Object, ObjectKind};
use gtk::{cairo, gio};

use crate::i18n::{n_, tr};
use crate::object_styles_pane::{PageToShow, page_dots, show_when_reached, style_name};

/// The kinds in the order that they are offered in, with their names in the
/// actions and for people.
const KINDS: [(ChartKind, &str, &str); 14] = [
    (ChartKind::Column, "column", n_("Column")),
    (
        ChartKind::StackedColumn,
        "stacked-column",
        n_("Stacked Column"),
    ),
    (ChartKind::Bar, "bar", n_("Bar")),
    (ChartKind::StackedBar, "stacked-bar", n_("Stacked Bar")),
    (ChartKind::Line, "line", n_("Line")),
    (ChartKind::Area, "area", n_("Area")),
    (ChartKind::StackedArea, "stacked-area", n_("Stacked Area")),
    (ChartKind::Pie, "pie", n_("Pie")),
    (ChartKind::Donut, "donut", n_("Donut")),
    (ChartKind::Scatter, "scatter", n_("Scatter")),
    (ChartKind::Bubble, "bubble", n_("Bubble")),
    (ChartKind::Mixed, "mixed", n_("Mixed")),
    (ChartKind::TwoAxis, "two-axis", n_("2-Axis")),
    (ChartKind::Radar, "radar", n_("Radar")),
];

/// How many types stand in a line.
const COLUMNS: u32 = 4;

/// How many color schemes the Chart button has.
const SCHEMES: usize = 6;

/// The size of the picture of a type, in pixels.
const SIZE: (i32, i32) = (72, 46);

/// How a chart of a kind shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// In 2D, with all its data.
    Flat,
    /// In 3D.
    Deep,
    /// In 2D, one set of data at a time.
    Interactive,
}

impl Form {
    const ALL: [Self; 3] = [Self::Flat, Self::Deep, Self::Interactive];

    fn name(self) -> String {
        tr(match self {
            Self::Flat => n_("2D"),
            Self::Deep => n_("3D"),
            Self::Interactive => n_("Interactive"),
        })
    }
}

/// A type of chart, as people choose one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChartType {
    /// The kind of chart.
    pub kind: ChartKind,
    /// How it shows.
    pub form: Form,
}

impl From<ChartKind> for ChartType {
    fn from(kind: ChartKind) -> Self {
        let form = Form::Flat;
        Self { kind, form }
    }
}

impl ChartType {
    /// The type of a chart.
    pub fn of(chart: &Chart) -> Self {
        let form = match chart.interactive {
            _ if chart.three_d => Form::Deep,
            Some(_) => Form::Interactive,
            None => Form::Flat,
        };
        let kind = chart.kind;
        Self { kind, form }
    }

    /// The types of a form.
    pub(crate) fn all(form: Form) -> impl Iterator<Item = Self> {
        let types = KINDS
            .iter()
            .map(move |(kind, ..)| Self { kind: *kind, form });
        types.filter(|of| of.exists())
    }

    fn exists(self) -> bool {
        match self.form {
            Form::Flat => true,
            Form::Deep => self.kind.has_3d(),
            Form::Interactive => self.kind.can_be_interactive(),
        }
    }

    /// The type that a parameter of the action of Insert > Chart names.
    pub fn from_action(name: &str) -> Option<Self> {
        let (name, form) = if let Some(name) = name.strip_suffix("-3d") {
            (name, Form::Deep)
        } else if let Some(name) = name.strip_suffix("-interactive") {
            (name, Form::Interactive)
        } else {
            (name, Form::Flat)
        };
        let (kind, ..) = KINDS.iter().find(|(_, id, _)| *id == name)?;
        let of = Self { kind: *kind, form };
        of.exists().then_some(of)
    }

    fn names(self) -> (&'static str, &'static str) {
        let at = KINDS.iter().find(|(kind, ..)| *kind == self.kind);
        at.map_or(("column", KINDS[0].2), |(_, id, name)| (id, name))
    }

    /// The name of the type where its form does not show beside it.
    pub fn name(self) -> String {
        let name = tr(self.names().1);
        match self.form {
            Form::Flat => name,
            Form::Deep => tr("3D {chart}").replace("{chart}", &name),
            Form::Interactive => tr("Interactive {chart}").replace("{chart}", &name),
        }
    }

    /// Makes a chart one of this type (GRF-04).
    pub fn give(self, chart: &mut Chart) {
        chart.set_kind(self.kind, &tr("Size"));
        chart.three_d = self.form == Form::Deep;
        chart.interactive =
            (self.form == Form::Interactive).then(|| chart.interactive.unwrap_or_default());
    }

    /// A chart that shows the type and little else, for its picture.
    fn example(self, look: &ChartLook) -> Chart {
        const VALUES: [[f64; 7]; 6] = [
            [30.0, 24.0, 38.0, 30.0, 34.0, 12.0, 4.0],
            [14.0, 34.0, 22.0, 44.0, 26.0, 8.0, 18.0],
            [22.0, 12.0, 30.0, 18.0, 6.0, 26.0, 38.0],
            [36.0, 18.0, 28.0, 10.0, 24.0, 40.0, 32.0],
            [10.0, 20.0, 40.0, 30.0, 0.0, 0.0, 0.0],
            [20.0, 30.0, 10.0, 26.0, 0.0, 0.0, 0.0],
        ];
        let mut chart = Chart::new(self.kind);
        let (rows, columns) = match self.kind {
            ChartKind::Bubble => (6, 4),
            ChartKind::Scatter => (4, 7),
            ChartKind::Pie | ChartKind::Donut => (4, 1),
            ChartKind::Radar => (2, 5),
            _ => (3, 4),
        };
        let row = |values: &[f64; 7]| {
            let values = values.iter().take(columns);
            values.map(|value| Some(Num(*value))).collect()
        };
        chart.data = ChartData {
            rows: vec![String::new(); rows],
            cols: vec![String::new(); columns],
            values: VALUES.iter().take(rows).map(row).collect(),
            formats: Vec::new(),
        };
        chart.three_d = self.form == Form::Deep;
        chart.legend = false;
        chart.category_axis.labels = false;
        for axis in [
            &mut chart.value_axis,
            &mut chart.value_axis2,
            &mut chart.x_axis,
        ] {
            axis.labels = false;
            axis.gridlines = false;
        }
        look.apply_to(&mut chart);
        chart
    }

    /// Its picture in a look.
    pub fn picture(self, look: &ChartLook, (width, height): (i32, i32)) -> gtk::DrawingArea {
        let area = gtk::DrawingArea::builder()
            .content_width(width)
            .content_height(height)
            .build();
        area.set_draw_func(self.drawing(look));
        area
    }

    /// What draws the type in a look, laid out when it first shows.
    pub fn drawing(
        self,
        look: &ChartLook,
    ) -> impl Fn(&gtk::DrawingArea, &cairo::Context, i32, i32) + 'static {
        /// How much larger the chart is than its picture, for thin lines.
        const SCALE: f64 = 2.0;
        // A round chart leaves room for its labels, which the picture lacks.
        let zoom = match (self.kind, self.form) {
            (ChartKind::Pie, Form::Flat) | (ChartKind::Donut, _) => 1.5,
            (ChartKind::Radar, _) => 2.0,
            _ => 1.0,
        };
        let look = look.clone();
        let list = OnceCell::new();
        move |_, cr, width, height| {
            // Laid out at one size, since the margins of a chart do not shrink
            // with it.
            let (full, tall) = (f64::from(SIZE.0), f64::from(SIZE.1));
            let list = list.get_or_init(|| {
                let (width, height) = (full * SCALE, tall * SCALE);
                let chart = self.example(&look);
                let no_text = |_: &str, _: f32| 0.0;
                let locale = Locale::default();
                let drawing = draw(&chart, width as f32, height as f32, &no_text, &locale);
                let frame = Frame::from_pt(0.0, 0.0, width, height);
                let kind = ObjectKind::Chart(Arc::new(chart));
                let mut placed = PlacedObject::alone(&Object::new(crate::ready::ID, kind, frame));
                placed.chart = Some(Arc::new(ChartLayout {
                    drawing,
                    labels: Vec::new(),
                }));
                desk_render::DisplayList::of_object(&placed)
            });
            let (width, height) = (f64::from(width), f64::from(height));
            cr.translate(width / 2.0, height / 2.0);
            let zoom = zoom * (width / full).min(height / tall) / SCALE;
            cr.scale(zoom, zoom);
            cr.translate(-full / 2.0 * SCALE, -tall / 2.0 * SCALE);
            crate::ready::paint(cr, list);
        }
    }
}

/// The types of a form, each with its picture and its name; `pick` runs with
/// the one that a click chooses.
fn grid(
    label: &str,
    form: Form,
    look: &ChartLook,
    current: Option<ChartType>,
    pick: impl Fn(ChartType) + 'static,
) -> gtk::FlowBox {
    let types: Vec<ChartType> = ChartType::all(form).collect();
    let picture = |of: &ChartType| {
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 2);
        tile.append(&of.picture(look, SIZE));
        let name = tr(of.names().1);
        let text = gtk::Label::builder()
            .label(&name)
            .css_classes(["caption"])
            .build();
        tile.append(&text);
        (tile.upcast(), name)
    };
    let items = types.iter().map(picture).collect();
    let current = types.iter().position(|of| Some(*of) == current);
    crate::table_styles::pictures(label, items, COLUMNS, current, move |at| pick(types[at]))
}

/// All the types under the names of their forms, for the row Chart Type.
pub fn all_types(
    look: &ChartLook,
    current: ChartType,
    pick: impl Fn(ChartType) + Clone + 'static,
) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for form in Form::ALL {
        content.append(&crate::ready::heading(&form.name()));
        content.append(&grid(&form.name(), form, look, Some(current), pick.clone()));
    }
    content
}

/// The types for the Chart button: those of a form at a time, with a page for
/// each of the first chart styles of the document. `pick` runs with the place
/// of the style and the type.
pub fn new_charts(
    styles: &[ChartStyle],
    pick: impl Fn(usize, ChartType) + Clone + 'static,
) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let forms = adw::ToggleGroup::builder().homogeneous(true).build();
    for form in Form::ALL {
        forms.add(adw::Toggle::builder().label(form.name()).build());
    }
    content.append(&forms);
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&holder);
    let styles: Vec<ChartStyle> = styles.iter().take(SCHEMES).cloned().collect();
    let page_shown = Rc::new(Cell::new(0));
    let show = move |form: Form| {
        while let Some(child) = holder.first_child() {
            holder.remove(&child);
        }
        let pages = adw::Carousel::builder().spacing(12).build();
        for (at, style) in styles.iter().enumerate() {
            let pick = pick.clone();
            let name = style_name(&style.name);
            let page = grid(&name, form, &style.look, None, move |of| pick(at, of));
            show_when_reached(&pages, &page);
            pages.append(&page);
            if at > 0 && at == page_shown.get() {
                PageToShow::new(&pages).show(page.upcast(), || {});
            }
        }
        let shown = page_shown.clone();
        pages.connect_page_changed(move |_, page| shown.set(page as usize));
        holder.append(&pages);
        holder.append(&page_dots(&pages));
    };
    show(Form::Flat);
    forms.connect_active_notify(move |forms| {
        if let Some(form) = Form::ALL.get(forms.active() as usize) {
            show(*form);
        }
    });
    content
}

/// The Chart submenu of the Insert menu.
pub fn menu() -> gio::Menu {
    menu_for("insert-chart-kind")
}

/// The types that the charts selected can change into.
pub(crate) fn change_menu() -> gio::Menu {
    menu_for("chart-type")
}

/// Every type, each with an action of the window that takes it.
fn menu_for(action: &str) -> gio::Menu {
    let menu = gio::Menu::new();
    for form in Form::ALL {
        let types = gio::Menu::new();
        for of in ChartType::all(form) {
            let end = match form {
                Form::Flat => "",
                Form::Deep => "-3d",
                Form::Interactive => "-interactive",
            };
            let (id, name) = of.names();
            let label = if form == Form::Deep {
                of.name()
            } else {
                tr(name)
            };
            let action = format!("win.{action}('{id}{end}')");
            types.append(Some(&label), Some(&action));
        }
        menu.append_section(Some(&form.name()), &types);
    }
    menu
}

// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Writes a chart as a part of a package, and its data as the workbook inside
//! it. Office refuses a chart whose elements are out of the order of the
//! schemas of ECMA-376, or that has one that its kind does not take.

use std::ops::Range;

use super::book::{self, Cells, Column, SHEET, letters};
use super::{
    Axis, AxisKind, CHART, Chart, Dash, Drawn, ErrorAmount, Errors, Fill, GradientWay, Group,
    Grouping, Labels, Legend, Look, Marker, Marks, OPAQUE, Paint, PictureFit, Place, Point, Series,
    Side, Symbol, TextLook, Title, Trend, TrendKind,
};
use crate::error::OoxmlError;
use crate::xml::Xml;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The parts that a chart is written as.
pub(crate) struct Written {
    /// The part of the chart.
    pub(crate) xml: String,
    /// The workbook with its data.
    pub(crate) book: Vec<u8>,
}

/// Writes a chart. `media` gives the relationship of one of the pictures of the
/// file, and `book` is that of the workbook.
pub(crate) fn write(
    chart: &Chart,
    book: &str,
    media: &mut dyn FnMut(usize) -> Option<String>,
) -> Result<Written, OoxmlError> {
    let (columns, places) = columns(chart);
    let mut writer = Writer {
        x: Xml::new(),
        media,
        three_d: chart.view.is_some(),
    };
    writer.space(chart, &places, book);
    Ok(Written {
        xml: writer.x.finish(),
        book: book::write(&columns)?,
    })
}

/// The columns of the sheet where the values of a series are.
struct Places {
    categories: Option<usize>,
    x: Option<usize>,
    values: usize,
    sizes: Option<usize>,
}

/// The columns of the sheet of a chart, and those of each series, in the order
/// of the groups.
fn columns(chart: &Chart) -> (Vec<Column<'_>>, Vec<Places>) {
    let series = || chart.groups.iter().flat_map(|group| &group.series);
    let mut columns: Vec<Column<'_>> = Vec::new();
    let categories = series().map(|s| &s.categories).find(|c| !c.is_empty());
    if let Some(categories) = categories {
        columns.push(Column {
            name: "",
            cells: Cells::Texts(categories),
        });
    }
    let mut places = Vec::new();
    // Series with the same values along x share their column.
    let mut last: Option<(usize, &[Option<f64>])> = None;
    for one in series() {
        let name = one.name.as_deref().unwrap_or_default();
        let mut add = |values| {
            let cells = Cells::Numbers(values);
            columns.push(Column { name, cells });
            columns.len() - 1
        };
        if let Some(x) = &one.x
            && last.is_none_or(|(_, last)| last != x)
        {
            last = Some((add(x), x));
        }
        places.push(Places {
            categories: categories.filter(|c| **c == one.categories).map(|_| 0),
            x: one.x.as_ref().and(last).map(|(column, _)| column),
            values: add(&one.values),
            sizes: one.sizes.as_deref().map(&mut add),
        });
    }
    (columns, places)
}

/// The reference of some rows of a column.
fn reference(column: usize, rows: Range<usize>) -> String {
    let letters = letters(column);
    let (first, last) = (rows.start + 1, rows.end.max(rows.start + 1));
    match first == last {
        true => format!("{SHEET}!${letters}${first}"),
        false => format!("{SHEET}!${letters}${first}:${letters}${last}"),
    }
}

struct Writer<'a> {
    x: Xml,
    media: &'a mut dyn FnMut(usize) -> Option<String>,
    three_d: bool,
}

impl Writer<'_> {
    /// An element with a value.
    fn val(&mut self, name: &str, value: &str) {
        self.x.empty(name, &[("val", value)]);
    }

    fn number(&mut self, name: &str, value: impl ToString) {
        self.val(name, &value.to_string());
    }

    fn flag(&mut self, name: &str, on: bool) {
        self.val(name, if on { "1" } else { "0" });
    }

    fn space(&mut self, chart: &Chart, places: &[Places], book: &str) {
        let names = [("xmlns:c", CHART), ("xmlns:a", A), ("xmlns:r", R)];
        self.x.open("c:chartSpace", &names);
        self.flag("c:date1904", false);
        self.flag("c:roundedCorners", false);
        self.x.open("c:chart", &[]);
        if let Some(title) = &chart.title {
            self.title(title);
        }
        self.flag("c:autoTitleDeleted", chart.title.is_none());
        if let Some(view) = chart.view {
            self.x.open("c:view3D", &[]);
            self.number("c:rotX", view.pitch.clamp(-90, 90));
            self.number("c:rotY", view.yaw.rem_euclid(360));
            self.flag(
                "c:rAngAx",
                !chart.groups.iter().any(|g| g.drawn == Drawn::Pie),
            );
            self.x.close("c:view3D");
        }
        self.x.open("c:plotArea", &[]);
        self.x.empty("c:layout", &[]);
        let mut places = places.iter();
        for group in &chart.groups {
            self.group(group, &mut places);
        }
        for axis in &chart.axes {
            self.axis(axis);
        }
        self.look("c:spPr", &chart.plot);
        self.x.close("c:plotArea");
        if let Some(legend) = &chart.legend {
            let series = || chart.groups.iter().flat_map(|group| &group.series);
            let trends = series().filter(|series| series.trend.is_some()).count();
            let count = series().count();
            self.legend(legend, count..count + trends);
        }
        self.flag("c:plotVisOnly", true);
        self.val("c:dispBlanksAs", "gap");
        self.x.close("c:chart");
        self.look("c:spPr", &chart.look);
        self.text("c:txPr", &chart.text);
        self.x.open("c:externalData", &[("r:id", book)]);
        self.flag("c:autoUpdate", false);
        self.x.close("c:externalData");
        self.x.close("c:chartSpace");
    }

    fn color(&mut self, (color, opacity): Paint) {
        let hex = color.hex();
        if opacity >= OPAQUE {
            self.x.empty("a:srgbClr", &[("val", &hex)]);
        } else {
            self.x.open("a:srgbClr", &[("val", &hex)]);
            self.number("a:alpha", opacity);
            self.x.close("a:srgbClr");
        }
    }

    fn solid(&mut self, color: Paint) {
        self.x.open("a:solidFill", &[]);
        self.color(color);
        self.x.close("a:solidFill");
    }

    fn fill(&mut self, fill: &Fill) {
        match fill {
            Fill::None => self.x.empty("a:noFill", &[]),
            Fill::Solid(color) => self.solid(*color),
            Fill::Gradient { stops, way } => {
                self.x.open("a:gradFill", &[("rotWithShape", "1")]);
                self.x.open("a:gsLst", &[]);
                for (at, color) in stops {
                    let at = (*at).min(OPAQUE).to_string();
                    self.x.open("a:gs", &[("pos", &at)]);
                    self.color(*color);
                    self.x.close("a:gs");
                }
                self.x.close("a:gsLst");
                match way {
                    GradientWay::Line(angle) => {
                        let angle = angle.rem_euclid(21_600_000).to_string();
                        (self.x).empty("a:lin", &[("ang", &angle), ("scaled", "0")]);
                    }
                    GradientWay::Point(x, y) => {
                        let (x, y) = ((*x).min(OPAQUE), (*y).min(OPAQUE));
                        let sides = [x, y, OPAQUE - x, OPAQUE - y].map(|side| side.to_string());
                        let [l, t, r, b] = &sides;
                        self.x.open("a:path", &[("path", "circle")]);
                        (self.x).empty("a:fillToRect", &[("l", l), ("t", t), ("r", r), ("b", b)]);
                        self.x.close("a:path");
                    }
                }
                self.x.close("a:gradFill");
            }
            Fill::Picture {
                media,
                fit,
                opacity,
            } => {
                let Some(id) = (self.media)(*media) else {
                    self.x.empty("a:noFill", &[]);
                    return;
                };
                self.x.open("a:blipFill", &[]);
                self.x.open("a:blip", &[("r:embed", &id)]);
                if *opacity < OPAQUE {
                    let amount = opacity.to_string();
                    self.x.empty("a:alphaModFix", &[("amt", &amount)]);
                }
                self.x.close("a:blip");
                match fit {
                    PictureFit::Stretch => {
                        self.x.open("a:stretch", &[]);
                        self.x.empty("a:fillRect", &[]);
                        self.x.close("a:stretch");
                    }
                    PictureFit::Tile(scale) => {
                        let scale = scale.to_string();
                        self.x.empty(
                            "a:tile",
                            &[
                                ("tx", "0"),
                                ("ty", "0"),
                                ("sx", &scale),
                                ("sy", &scale),
                                ("flip", "none"),
                                ("algn", "tl"),
                            ],
                        );
                    }
                }
                self.x.close("a:blipFill");
            }
        }
    }

    fn look(&mut self, name: &str, look: &Look) {
        if *look == Look::default() {
            return;
        }
        self.x.open(name, &[]);
        if let Some(fill) = &look.fill {
            self.fill(fill);
        }
        match look.line {
            None => {}
            Some(None) => {
                self.x.open("a:ln", &[]);
                self.x.empty("a:noFill", &[]);
                self.x.close("a:ln");
            }
            Some(Some(line)) => {
                // The widest line of the format is of 1584 points.
                let width = line.width.clamp(0, 20_116_800).to_string();
                self.x.open("a:ln", &[("w", &width)]);
                self.solid(line.color);
                let dash = match line.dash {
                    Dash::Solid => "solid",
                    Dash::Dash => "dash",
                    Dash::Dot => "sysDot",
                };
                self.val("a:prstDash", dash);
                self.x.empty("a:round", &[]);
                self.x.close("a:ln");
            }
        }
        if let Some(shadow) = look.shadow {
            let [blur, distance, direction] = [
                shadow.blur.max(0),
                shadow.distance.max(0),
                shadow.direction.rem_euclid(21_600_000),
            ]
            .map(|n| n.to_string());
            self.x.open("a:effectLst", &[]);
            self.x.open(
                "a:outerShdw",
                &[
                    ("blurRad", &blur),
                    ("dist", &distance),
                    ("dir", &direction),
                    ("algn", "ctr"),
                    ("rotWithShape", "0"),
                ],
            );
            self.color(shadow.color);
            self.x.close("a:outerShdw");
            self.x.close("a:effectLst");
        }
        self.x.close(name);
    }

    /// The properties of the text of a paragraph.
    fn letters(&mut self, text: &TextLook, name: &str) {
        let flag = |on: bool| if on { "1" } else { "0" };
        let size = text.size.map(|size| size.clamp(100, 400_000).to_string());
        let mut attrs = Vec::new();
        if let Some(size) = &size {
            attrs.push(("sz", size.as_str()));
        }
        attrs.extend(text.bold.map(|on| ("b", flag(on))));
        attrs.extend(text.italic.map(|on| ("i", flag(on))));
        (attrs).extend((text.underline).map(|on| ("u", if on { "sng" } else { "none" })));
        let strike = |on| if on { "sngStrike" } else { "noStrike" };
        attrs.extend(text.strike.map(|on| ("strike", strike(on))));
        self.x.open(name, &attrs);
        if let Some(color) = text.color {
            self.solid((color, OPAQUE));
        }
        if let Some(font) = &text.font {
            for script in ["a:latin", "a:ea", "a:cs"] {
                self.x.empty(script, &[("typeface", font)]);
            }
        }
        self.x.close(name);
    }

    fn body(&mut self, text: &TextLook) {
        let angle = text.rotation.map(|angle| angle.to_string());
        match &angle {
            Some(angle) => (self.x).empty("a:bodyPr", &[("rot", angle), ("vert", "horz")]),
            None => self.x.empty("a:bodyPr", &[]),
        }
        self.x.empty("a:lstStyle", &[]);
    }

    fn text(&mut self, name: &str, text: &TextLook) {
        if *text == TextLook::default() {
            return;
        }
        self.x.open(name, &[]);
        self.body(text);
        self.x.open("a:p", &[]);
        self.x.open("a:pPr", &[]);
        self.letters(text, "a:defRPr");
        self.x.close("a:pPr");
        self.x.empty("a:endParaRPr", &[]);
        self.x.close("a:p");
        self.x.close(name);
    }

    fn title(&mut self, title: &Title) {
        self.x.open("c:title", &[]);
        self.x.open("c:tx", &[]);
        self.x.open("c:rich", &[]);
        self.body(&title.text);
        for line in title.words.split('\n') {
            self.x.open("a:p", &[]);
            self.x.open("a:pPr", &[]);
            self.letters(&title.text, "a:defRPr");
            self.x.close("a:pPr");
            self.x.open("a:r", &[]);
            self.letters(&title.text, "a:rPr");
            self.x.element("a:t", &[], line);
            self.x.close("a:r");
            self.x.close("a:p");
        }
        self.x.close("c:rich");
        self.x.close("c:tx");
        self.flag("c:overlay", false);
        self.look("c:spPr", &title.look);
        self.x.close("c:title");
    }

    /// The legend without the entries of the trendlines, `trends`, which Office
    /// puts after those of the series.
    fn legend(&mut self, legend: &Legend, trends: Range<usize>) {
        self.x.open("c:legend", &[]);
        self.val("c:legendPos", "t");
        for entry in trends {
            self.x.open("c:legendEntry", &[]);
            self.number("c:idx", entry);
            self.flag("c:delete", true);
            self.x.close("c:legendEntry");
        }
        if let Some(place) = legend.place {
            self.x.open("c:layout", &[]);
            self.x.open("c:manualLayout", &[]);
            self.val("c:xMode", "edge");
            self.val("c:yMode", "edge");
            for (name, share) in ["c:x", "c:y", "c:w"].into_iter().zip(place) {
                self.number(name, share);
            }
            self.x.close("c:manualLayout");
            self.x.close("c:layout");
        }
        self.flag("c:overlay", false);
        self.look("c:spPr", &legend.look);
        self.text("c:txPr", &legend.text);
        self.x.close("c:legend");
    }

    fn group<'p>(&mut self, group: &Group, places: &mut impl Iterator<Item = &'p Places>) {
        let deep = self.three_d;
        let name = match (group.drawn, deep) {
            (Drawn::Columns | Drawn::Bars, false) => "c:barChart",
            (Drawn::Columns | Drawn::Bars, true) => "c:bar3DChart",
            (Drawn::Lines, false) => "c:lineChart",
            (Drawn::Lines, true) => "c:line3DChart",
            (Drawn::Areas, false) => "c:areaChart",
            (Drawn::Areas, true) => "c:area3DChart",
            (Drawn::Pie, false) => "c:pieChart",
            (Drawn::Pie, true) => "c:pie3DChart",
            (Drawn::Ring(_), _) => "c:doughnutChart",
            (Drawn::Points, _) => "c:scatterChart",
            (Drawn::Bubbles, _) => "c:bubbleChart",
            (Drawn::Radar | Drawn::FilledRadar, _) => "c:radarChart",
        };
        self.x.open(name, &[]);
        let bars = matches!(group.drawn, Drawn::Columns | Drawn::Bars);
        let round = matches!(group.drawn, Drawn::Pie | Drawn::Ring(_));
        match group.drawn {
            Drawn::Columns => self.val("c:barDir", "col"),
            Drawn::Bars => self.val("c:barDir", "bar"),
            Drawn::Points => self.val("c:scatterStyle", "lineMarker"),
            Drawn::Radar => self.val("c:radarStyle", "marker"),
            Drawn::FilledRadar => self.val("c:radarStyle", "filled"),
            _ => {}
        }
        if bars || matches!(group.drawn, Drawn::Lines | Drawn::Areas) {
            self.val(
                "c:grouping",
                match group.grouping {
                    Grouping::Apart if bars => "clustered",
                    Grouping::Apart => "standard",
                    Grouping::Stacked => "stacked",
                    Grouping::Percent => "percentStacked",
                },
            );
        }
        self.flag("c:varyColors", round);
        for (series, places) in group.series.iter().zip(places) {
            self.series(group, series, places);
        }
        match group.drawn {
            Drawn::Columns | Drawn::Bars => {
                if let Some(gap) = group.gap {
                    self.number("c:gapWidth", gap.min(500));
                }
                match (deep, group.overlap) {
                    (false, Some(overlap)) => {
                        self.number("c:overlap", overlap.clamp(-100, 100));
                    }
                    (true, _) if group.cylinders => self.val("c:shape", "cylinder"),
                    (true, _) => self.val("c:shape", "box"),
                    _ => {}
                }
            }
            Drawn::Lines if !deep => self.flag("c:marker", true),
            Drawn::Pie if !deep => self.number("c:firstSliceAng", group.first_angle % 361),
            Drawn::Ring(hole) => {
                self.number("c:firstSliceAng", group.first_angle % 361);
                self.number("c:holeSize", hole.clamp(10, 90));
            }
            Drawn::Bubbles => {
                if let Some(scale) = group.bubble_scale {
                    self.number("c:bubbleScale", scale.min(300));
                }
                self.flag("c:showNegBubbles", group.negative_bubbles);
                self.val(
                    "c:sizeRepresents",
                    if group.by_width { "w" } else { "area" },
                );
            }
            _ => {}
        }
        for axis in &group.axes {
            self.number("c:axId", axis);
        }
        if bars && deep && group.axes.len() == 2 {
            self.number("c:axId", 0);
        }
        self.x.close(name);
    }

    /// Texts that come from a column.
    fn texts(&mut self, column: Option<usize>, rows: Range<usize>, texts: &[String]) {
        if let Some(column) = column {
            self.x.open("c:strRef", &[]);
            self.x.element("c:f", &[], &reference(column, rows));
        }
        let name = if column.is_some() {
            "c:strCache"
        } else {
            "c:strLit"
        };
        self.x.open(name, &[]);
        self.number("c:ptCount", texts.len());
        for (at, text) in texts.iter().enumerate() {
            self.x.open("c:pt", &[("idx", &at.to_string())]);
            self.x.element("c:v", &[], text);
            self.x.close("c:pt");
        }
        self.x.close(name);
        if column.is_some() {
            self.x.close("c:strRef");
        }
    }

    /// Numbers that come from a column, or that stand by themselves.
    fn numbers(&mut self, column: Option<usize>, values: &[Option<f64>], code: Option<&str>) {
        if let Some(column) = column {
            self.x.open("c:numRef", &[]);
            let reference = reference(column, 1..values.len() + 1);
            self.x.element("c:f", &[], &reference);
        }
        let name = if column.is_some() {
            "c:numCache"
        } else {
            "c:numLit"
        };
        self.x.open(name, &[]);
        self.x
            .element("c:formatCode", &[], code.unwrap_or("General"));
        self.number("c:ptCount", values.len());
        for (at, value) in values.iter().enumerate() {
            if let Some(value) = value.filter(|value| value.is_finite()) {
                self.x.open("c:pt", &[("idx", &at.to_string())]);
                self.x.element("c:v", &[], &value.to_string());
                self.x.close("c:pt");
            }
        }
        self.x.close(name);
        if column.is_some() {
            self.x.close("c:numRef");
        }
    }

    fn series(&mut self, group: &Group, series: &Series, places: &Places) {
        let drawn = group.drawn;
        self.x.open("c:ser", &[]);
        self.number("c:idx", series.order);
        self.number("c:order", series.order);
        if let Some(name) = &series.name {
            self.x.open("c:tx", &[]);
            self.texts(Some(places.values), 0..1, std::slice::from_ref(name));
            self.x.close("c:tx");
        }
        self.look("c:spPr", &series.look);
        match drawn {
            Drawn::Columns | Drawn::Bars | Drawn::Bubbles => self.flag("c:invertIfNegative", false),
            Drawn::Lines | Drawn::Points | Drawn::Radar => {
                if let Some(marker) = &series.marker {
                    self.marker(marker);
                }
            }
            Drawn::Pie | Drawn::Ring(_) if series.explosion > 0 => {
                self.number("c:explosion", series.explosion);
            }
            _ => {}
        }
        for point in &series.points {
            self.point(drawn, point);
        }
        self.all_labels(group, series);
        let round = matches!(drawn, Drawn::Pie | Drawn::Ring(_));
        let radar = matches!(drawn, Drawn::Radar | Drawn::FilledRadar);
        if !round && !radar && !self.three_d {
            if let Some(trend) = &series.trend
                && group.grouping == Grouping::Apart
            {
                self.trend(trend);
            }
            // Those of a line or of a set of bars go along the values only.
            let points = matches!(drawn, Drawn::Points | Drawn::Bubbles);
            for errors in series.errors.iter().filter(|e| points || !e.along_x) {
                self.errors(drawn, errors);
            }
        }
        let code = series.code.as_deref();
        if matches!(drawn, Drawn::Points | Drawn::Bubbles) {
            if let Some(x) = &series.x {
                self.x.open("c:xVal", &[]);
                self.numbers(places.x, x, None);
                self.x.close("c:xVal");
            }
            self.x.open("c:yVal", &[]);
            self.numbers(Some(places.values), &series.values, code);
            self.x.close("c:yVal");
            if drawn == Drawn::Bubbles {
                self.x.open("c:bubbleSize", &[]);
                let sizes = series.sizes.as_ref().unwrap_or(&series.values);
                self.numbers(places.sizes.or(Some(places.values)), sizes, None);
                self.x.close("c:bubbleSize");
                self.flag("c:bubble3D", false);
            } else {
                self.flag("c:smooth", series.smooth);
            }
        } else {
            if !series.categories.is_empty() {
                self.x.open("c:cat", &[]);
                let rows = 1..series.categories.len() + 1;
                self.texts(places.categories, rows, &series.categories);
                self.x.close("c:cat");
            }
            self.x.open("c:val", &[]);
            self.numbers(Some(places.values), &series.values, code);
            self.x.close("c:val");
            if drawn == Drawn::Lines {
                self.flag("c:smooth", series.smooth);
            }
        }
        self.x.close("c:ser");
    }

    fn marker(&mut self, marker: &Marker) {
        self.x.open("c:marker", &[]);
        let symbol = match marker.symbol {
            None => Some("none"),
            Some(Symbol::Automatic) => None,
            Some(Symbol::Circle) => Some("circle"),
            Some(Symbol::Square) => Some("square"),
            Some(Symbol::Diamond) => Some("diamond"),
            Some(Symbol::Triangle) => Some("triangle"),
        };
        if let Some(symbol) = symbol {
            self.val("c:symbol", symbol);
        }
        if let Some(size) = marker.size {
            self.number("c:size", size.clamp(2, 72));
        }
        self.look("c:spPr", &marker.look);
        self.x.close("c:marker");
    }

    fn point(&mut self, drawn: Drawn, point: &Point) {
        if point.look == Look::default() && point.explosion.is_none() {
            return;
        }
        self.x.open("c:dPt", &[]);
        self.number("c:idx", point.index);
        if matches!(drawn, Drawn::Columns | Drawn::Bars | Drawn::Bubbles) {
            self.flag("c:invertIfNegative", false);
        }
        self.flag("c:bubble3D", false);
        if let Some(explosion) = point.explosion {
            self.number("c:explosion", explosion);
        }
        self.look("c:spPr", &point.look);
        self.x.close("c:dPt");
    }

    /// The labels of a series, with those of its points.
    fn all_labels(&mut self, group: &Group, series: &Series) {
        let own = || {
            let points = series.points.iter();
            points.filter_map(|point| Some((point.index, point.labels.as_ref()?)))
        };
        if series.labels.is_none() && own().next().is_none() {
            return;
        }
        self.x.open("c:dLbls", &[]);
        for (index, labels) in own() {
            self.x.open("c:dLbl", &[]);
            self.number("c:idx", index);
            match labels.show() {
                true => self.labels(group, labels),
                false => self.flag("c:delete", true),
            }
            self.x.close("c:dLbl");
        }
        self.labels(group, series.labels.as_ref().unwrap_or(&Labels::default()));
        let round = matches!(group.drawn, Drawn::Pie | Drawn::Ring(_));
        if round {
            self.flag("c:showLeaderLines", false);
        }
        self.x.close("c:dLbls");
    }

    fn labels(&mut self, group: &Group, labels: &Labels) {
        if let Some(code) = &labels.code {
            let attrs = [("formatCode", code.as_str()), ("sourceLinked", "0")];
            self.x.empty("c:numFmt", &attrs);
        }
        self.text("c:txPr", &labels.text);
        if let Some(place) = labels.place.filter(|p| takes(group, self.three_d, *p)) {
            let place = match place {
                Place::Center => "ctr",
                Place::InsideEnd => "inEnd",
                Place::InsideBase => "inBase",
                Place::OutsideEnd => "outEnd",
                Place::Above => "t",
                Place::Below => "b",
                Place::Left => "l",
                Place::Right => "r",
            };
            self.val("c:dLblPos", place);
        }
        for (name, on) in [
            ("c:showLegendKey", false),
            ("c:showVal", labels.value),
            ("c:showCatName", labels.category),
            ("c:showSerName", labels.series),
            ("c:showPercent", labels.percent),
            ("c:showBubbleSize", labels.size),
        ] {
            self.flag(name, on);
        }
    }

    fn trend(&mut self, trend: &Trend) {
        self.x.open("c:trendline", &[]);
        if let Some(name) = &trend.name {
            self.x.element("c:name", &[], name);
        }
        self.look("c:spPr", &trend.look);
        let kind = match trend.kind {
            TrendKind::Linear => "linear",
            TrendKind::Logarithmic => "log",
            TrendKind::Polynomial(_) => "poly",
            TrendKind::Power => "power",
            TrendKind::Exponential => "exp",
            TrendKind::MovingAverage(_) => "movingAvg",
        };
        self.val("c:trendlineType", kind);
        match trend.kind {
            TrendKind::Polynomial(degree) => self.number("c:order", degree.clamp(2, 6)),
            TrendKind::MovingAverage(points) => self.number("c:period", points.max(2)),
            _ => {}
        }
        self.flag("c:dispRSqr", trend.r_squared);
        self.flag("c:dispEq", trend.equation);
        self.x.close("c:trendline");
    }

    fn errors(&mut self, drawn: Drawn, errors: &Errors) {
        self.x.open("c:errBars", &[]);
        // Office does not write the direction of those of bars.
        if !matches!(drawn, Drawn::Columns | Drawn::Bars) {
            self.val("c:errDir", if errors.along_x { "x" } else { "y" });
        }
        let sides = match (errors.over, errors.under) {
            (true, false) => "plus",
            (false, true) => "minus",
            _ => "both",
        };
        self.val("c:errBarType", sides);
        let (kind, value) = match &errors.amount {
            ErrorAmount::Fixed(value) => ("fixedVal", Some(*value)),
            ErrorAmount::Percent(value) => ("percentage", Some(*value)),
            ErrorAmount::Deviations(value) => ("stdDev", Some(*value)),
            ErrorAmount::StandardError => ("stdErr", None),
            ErrorAmount::Each(..) => ("cust", None),
        };
        self.val("c:errValType", kind);
        self.flag("c:noEndCap", !errors.ends);
        if let ErrorAmount::Each(over, under) = &errors.amount {
            for (name, values) in [("c:plus", over), ("c:minus", under)] {
                self.x.open(name, &[]);
                self.numbers(None, values, None);
                self.x.close(name);
            }
        }
        if let Some(value) = value {
            self.number("c:val", value);
        }
        self.look("c:spPr", &errors.look);
        self.x.close("c:errBars");
    }

    fn axis(&mut self, axis: &Axis) {
        let name = match axis.kind {
            AxisKind::Categories => "c:catAx",
            AxisKind::Values => "c:valAx",
            AxisKind::Series => "c:serAx",
        };
        self.x.open(name, &[]);
        self.number("c:axId", axis.id);
        self.x.open("c:scaling", &[]);
        if let Some(base) = axis.log {
            self.number("c:logBase", base.clamp(2.0, 1000.0));
        }
        self.val(
            "c:orientation",
            if axis.reversed { "maxMin" } else { "minMax" },
        );
        for (name, value) in [("c:max", axis.max), ("c:min", axis.min)] {
            if let Some(value) = value {
                self.number(name, value);
            }
        }
        self.x.close("c:scaling");
        self.flag("c:delete", axis.hidden);
        let side = match axis.side {
            Side::Left => "l",
            Side::Right => "r",
            Side::Top => "t",
            Side::Bottom => "b",
        };
        self.val("c:axPos", side);
        for (name, look) in [
            ("c:majorGridlines", &axis.grid),
            ("c:minorGridlines", &axis.minor_grid),
        ] {
            if let Some(look) = look {
                self.x.open(name, &[]);
                self.look("c:spPr", look);
                self.x.close(name);
            }
        }
        if let Some(title) = &axis.title {
            self.title(title);
        }
        let (code, linked) = match &axis.code {
            Some(code) => (code.as_str(), "0"),
            None => ("General", "1"),
        };
        (self.x).empty(
            "c:numFmt",
            &[("formatCode", code), ("sourceLinked", linked)],
        );
        for (name, marks) in [
            ("c:majorTickMark", axis.marks),
            ("c:minorTickMark", axis.minor_marks),
        ] {
            let marks = match marks {
                Marks::None => "none",
                Marks::In => "in",
                Marks::Out => "out",
                Marks::Cross => "cross",
            };
            self.val(name, marks);
        }
        self.val("c:tickLblPos", if axis.labels { "nextTo" } else { "none" });
        self.look("c:spPr", &axis.look);
        self.text("c:txPr", &axis.text);
        self.number("c:crossAx", axis.cross);
        self.val("c:crosses", if axis.at_end { "max" } else { "autoZero" });
        match axis.kind {
            AxisKind::Categories => {
                self.flag("c:auto", false);
                self.val("c:lblAlgn", "ctr");
                self.number("c:lblOffset", 100);
                if let Some(every) = axis.every {
                    self.number("c:tickLblSkip", every.max(1));
                }
                self.flag("c:noMultiLvlLbl", true);
            }
            AxisKind::Values => {
                self.val(
                    "c:crossBetween",
                    if axis.on_marks { "midCat" } else { "between" },
                );
                for (name, step) in [("c:majorUnit", axis.major), ("c:minorUnit", axis.minor)] {
                    if let Some(step) = step.filter(|step| *step > 0.0 && step.is_finite()) {
                        self.number(name, step);
                    }
                }
            }
            AxisKind::Series => {}
        }
        self.x.close(name);
    }
}

/// Whether the labels of a group can be in a place: Office says that a file
/// with one in another is damaged.
fn takes(group: &Group, three_d: bool, place: Place) -> bool {
    use Place::{Above, Below, Center, InsideBase, InsideEnd, Left, OutsideEnd, Right};
    match group.drawn {
        _ if three_d => {
            group.drawn == Drawn::Pie && matches!(place, Center | InsideEnd | OutsideEnd)
        }
        Drawn::Columns | Drawn::Bars => match place {
            Center | InsideEnd | InsideBase => true,
            OutsideEnd => group.grouping == Grouping::Apart,
            _ => false,
        },
        Drawn::Lines | Drawn::Points | Drawn::Bubbles => {
            matches!(place, Above | Below | Left | Right | Center)
        }
        Drawn::Pie => matches!(place, Center | InsideEnd | OutsideEnd),
        Drawn::Areas | Drawn::Ring(_) | Drawn::Radar | Drawn::FilledRadar => false,
    }
}

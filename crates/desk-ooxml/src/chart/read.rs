// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Reads a chart from its part of a package. Its values are those that the part
//! keeps, and the workbook with them is not opened.

use super::{
    Axis, AxisKind, Chart, Dash, Drawn, ErrorAmount, Errors, Fill, GradientWay, Group, Grouping,
    Labels, Legend, Look, Marker, Marks, OPAQUE, Paint, PictureFit, Place, Point, Series, Shadow,
    Side, Stroke, Symbol, TextLook, Title, Trend, TrendKind, Values, View,
};
use crate::dml::Theme;
use crate::tree::Element;

/// The most values of the charts of one document, with those that no point has:
/// a point says its place, and a small file can say one far away.
pub const MAX_VALUES: usize = 1 << 22;

/// The most stops of a gradient.
const MAX_STOPS: usize = 100;

/// The most characters of the name of a font.
const MAX_FONT: usize = 255;

/// What reading a chart needs from the file around it.
pub(crate) struct Around<'a> {
    pub(crate) theme: &'a Theme,
    /// The place among the media of the picture of a relationship.
    pub(crate) media: &'a mut dyn FnMut(&str) -> Option<usize>,
    /// How many more values the charts of the document can have.
    pub(crate) left: &'a mut usize,
}

/// The chart of a `c:chartSpace`; none when it has no series, or more values
/// than the document can still have.
pub(crate) fn read(root: &Element, around: Around<'_>) -> Option<Chart> {
    if !root.is("c:chartSpace") {
        return None;
    }
    let mut reader = Reader { around };
    let whole = root.child("c:chart")?;
    let area = whole.child("c:plotArea")?;
    let mut order = 0;
    let mut groups = Vec::new();
    for e in area.elements() {
        if let Some(drawn) = drawn(e) {
            groups.push(reader.group(e, drawn, &mut order)?);
        }
    }
    if groups.iter().all(|group| group.series.is_empty()) {
        return None;
    }
    let axes = area.elements().filter_map(|e| {
        let kind = match e.name.as_str() {
            "c:catAx" | "c:dateAx" => AxisKind::Categories,
            "c:valAx" => AxisKind::Values,
            "c:serAx" => AxisKind::Series,
            _ => return None,
        };
        Some(reader.axis(e, kind))
    });
    let axes = axes.take(16).collect();
    let deleted = on(whole, "c:autoTitleDeleted", false);
    let mut title = whole.child("c:title").map(|e| reader.title(e));
    // The title of a chart with one series says its name until it has words of
    // its own.
    if !deleted && title.as_ref().is_some_and(|title| title.words.is_empty()) {
        let mut series = groups.iter().flat_map(|group: &Group| &group.series);
        if let (Some(title), Some(one), None) = (&mut title, series.next(), series.next()) {
            title.words = one.name.clone().unwrap_or_default();
        }
    }
    let view = whole.child("c:view3D");
    let deep = area.elements().any(|e| e.name.contains("3D"));
    Some(Chart {
        title: title.filter(|title| !title.words.is_empty()),
        view: deep.then(|| View {
            pitch: view.and_then(|v| whole_number(v, "c:rotX")).unwrap_or(15),
            yaw: view.and_then(|v| whole_number(v, "c:rotY")).unwrap_or(20),
        }),
        groups,
        axes,
        plot: reader.look(area.child("c:spPr")),
        legend: whole.child("c:legend").map(|e| Legend {
            place: e.child("c:layout").and_then(place),
            look: reader.look(e.child("c:spPr")),
            text: reader.text(e.child("c:txPr")),
        }),
        look: reader.look(root.child("c:spPr")),
        text: reader.text(root.child("c:txPr")),
        accents: reader.around.theme.accents(),
    })
}

/// What an element of the plot is drawn as.
fn drawn(e: &Element) -> Option<Drawn> {
    Some(match e.name.as_str() {
        "c:barChart" | "c:bar3DChart" => match val(e, "c:barDir") {
            Some("bar") => Drawn::Bars,
            _ => Drawn::Columns,
        },
        // The prices of stocks are lines.
        "c:lineChart" | "c:line3DChart" | "c:stockChart" => Drawn::Lines,
        "c:areaChart" | "c:area3DChart" | "c:surfaceChart" | "c:surface3DChart" => Drawn::Areas,
        "c:pieChart" | "c:pie3DChart" | "c:ofPieChart" => Drawn::Pie,
        "c:doughnutChart" => {
            Drawn::Ring(whole_number(e, "c:holeSize").map_or(50, |hole| hole.clamp(0, 99) as u8))
        }
        "c:scatterChart" => Drawn::Points,
        "c:bubbleChart" => Drawn::Bubbles,
        "c:radarChart" => match val(e, "c:radarStyle") {
            Some("filled") => Drawn::FilledRadar,
            _ => Drawn::Radar,
        },
        _ => return None,
    })
}

/// What a child element says in its `val`.
fn val<'e>(e: &'e Element, name: &str) -> Option<&'e str> {
    e.child(name)?.attr("val").map(str::trim)
}

/// Whether a child element says so: one with no `val` does.
fn on(e: &Element, name: &str, without: bool) -> bool {
    match e.child(name) {
        Some(e) => !matches!(e.attr("val").map(str::trim), Some("0" | "false")),
        None => without,
    }
}

fn finite(value: &str) -> Option<f64> {
    let value = value.trim();
    // Those of the Strict form are percentages, as `50%`.
    let value = value.strip_suffix('%').unwrap_or(value);
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn number(e: &Element, name: &str) -> Option<f64> {
    val(e, name).and_then(finite)
}

fn whole_number(e: &Element, name: &str) -> Option<i32> {
    number(e, name).map(|value| value.round() as i32)
}

/// A measure, within those the format allows, so that it can be counted
/// with.
fn attribute(e: &Element, name: &str) -> Option<i64> {
    (e.attr(name).and_then(finite)).map(|value| value.clamp(-3e13, 3e13) as i64)
}

/// A share of an attribute, in thousandths of a percent.
fn share(e: &Element, name: &str) -> Option<u32> {
    let value = e.attr(name)?;
    let of_strict = if value.ends_with('%') { 1000.0 } else { 1.0 };
    finite(value).map(|value| (value * of_strict).round() as u32)
}

/// The left, the top and the width of a manual layout from the edges.
fn place(e: &Element) -> Option<[f64; 3]> {
    let layout = e.child("c:manualLayout")?;
    let edge = |name| val(layout, name) == Some("edge");
    if !edge("c:xMode") || !edge("c:yMode") {
        return None;
    }
    let share = |name| number(layout, name).map(|share| share.clamp(0.0, 1.0));
    Some([share("c:x")?, share("c:y")?, share("c:w")?])
}

/// The place of a point, when it is one that a chart can have.
fn index(point: &Element) -> Option<usize> {
    let at: usize = point.attr("idx")?.trim().parse().ok()?;
    (at < MAX_VALUES).then_some(at)
}

/// The values that a reference or a list keeps, by their place, with the code of
/// their format.
struct Cached {
    points: Vec<(usize, String)>,
    code: Option<String>,
    /// Whether they are numbers and not text.
    numbers: bool,
}

struct Reader<'a> {
    around: Around<'a>,
}

impl Reader<'_> {
    fn group(&mut self, e: &Element, drawn: Drawn, order: &mut u32) -> Option<Group> {
        let marks = on(e, "c:marker", false);
        // Those of the series that say nothing of them.
        let labels = e.child("c:dLbls").and_then(|labels| self.labels(labels));
        let mut series = Vec::new();
        for one in e.children_named("c:ser") {
            let (place, mut own) = self.series(one, drawn, marks, *order)?;
            if one.child("c:dLbls").is_none() {
                own.labels.clone_from(&labels);
            }
            series.push((place, own));
            *order += 1;
        }
        // They come in the order that the person gave.
        series.sort_by_key(|(place, _)| *place);
        let percent = |value: i32| value.clamp(0, 500) as u16;
        Some(Group {
            drawn,
            grouping: match val(e, "c:grouping") {
                Some("stacked") => Grouping::Stacked,
                Some("percentStacked") => Grouping::Percent,
                _ => Grouping::Apart,
            },
            series: series.into_iter().map(|(_, series)| series).collect(),
            gap: whole_number(e, "c:gapWidth").map(percent),
            overlap: whole_number(e, "c:overlap").map(|value| value.clamp(-100, 100) as i8),
            cylinders: val(e, "c:shape") == Some("cylinder"),
            first_angle: whole_number(e, "c:firstSliceAng").map_or(0, |a| a.rem_euclid(360) as u16),
            bubble_scale: whole_number(e, "c:bubbleScale").map(percent),
            by_width: val(e, "c:sizeRepresents") == Some("w"),
            negative_bubbles: on(e, "c:showNegBubbles", false),
            axes: e
                .children_named("c:axId")
                .filter_map(|id| id.attr("val")?.trim().parse().ok())
                .take(3)
                .collect(),
        })
    }

    fn series(
        &mut self,
        e: &Element,
        drawn: Drawn,
        marks: bool,
        order: u32,
    ) -> Option<(i32, Series)> {
        let name = e.child("c:tx").and_then(|tx| match tx.child("c:v") {
            Some(own) => Some(own.text()),
            None => cached(tx).points.into_iter().next().map(|(_, name)| name),
        });
        let categories = e.child("c:cat").map(cached);
        let values = e.child("c:val").or(e.child("c:yVal")).map(cached);
        let x = e.child("c:xVal").map(cached);
        let sizes = e.child("c:bubbleSize").map(cached);
        let code = values.as_ref().and_then(|values| values.code.clone());
        let named = categories.as_ref().or(x.as_ref());
        let named = named.filter(|names| names.numbers);
        let category_code = named.and_then(|names| names.code.clone());
        Some((
            whole_number(e, "c:order").unwrap_or(order as i32),
            Series {
                order,
                name,
                categories: categories.map_or(Some(Vec::new()), |c| self.texts(c))?,
                category_code,
                // Text along x counts the points.
                x: match x.filter(|x| x.numbers) {
                    Some(x) => Some(self.values(x)?),
                    None => None,
                },
                values: values.map_or(Some(Vec::new()), |v| self.values(v))?,
                sizes: match sizes {
                    Some(sizes) => Some(self.values(sizes)?),
                    None => None,
                },
                code,
                look: self.look(e.child("c:spPr")),
                marker: match (drawn, e.child("c:marker")) {
                    (Drawn::Lines | Drawn::Points | Drawn::Radar, Some(marker)) => {
                        Some(self.marker(marker))
                    }
                    // Those that the program chooses, for all the lines.
                    (Drawn::Lines, None) if !marks => None,
                    (Drawn::Lines | Drawn::Points | Drawn::Radar, None) => Some(Marker {
                        symbol: Some(Symbol::Automatic),
                        ..Marker::default()
                    }),
                    _ => None,
                },
                points: self.points(e),
                explosion: explosion(e).unwrap_or(0),
                labels: e.child("c:dLbls").and_then(|labels| self.labels(labels)),
                trend: e.child("c:trendline").map(|trend| self.trend(trend)),
                errors: (e.children_named("c:errBars").take(2))
                    .filter_map(|errors| self.errors(errors))
                    .collect(),
                smooth: on(e, "c:smooth", false),
            },
        ))
    }

    /// Takes the room of so many values; none when there is no more.
    fn spend(&mut self, values: usize) -> Option<()> {
        *self.around.left = self.around.left.checked_sub(values)?;
        Some(())
    }

    fn values(&mut self, from: Cached) -> Option<Values> {
        let length = from.points.iter().map(|(at, _)| at + 1).max().unwrap_or(0);
        self.spend(length)?;
        let mut values = vec![None; length];
        for (at, value) in &from.points {
            if let Some(place) = values.get_mut(*at) {
                *place = finite(value);
            }
        }
        Some(values)
    }

    fn texts(&mut self, from: Cached) -> Option<Vec<String>> {
        let length = from.points.iter().map(|(at, _)| at + 1).max().unwrap_or(0);
        self.spend(length)?;
        let mut texts = vec![String::new(); length];
        for (at, text) in from.points {
            if let Some(place) = texts.get_mut(at) {
                *place = text;
            }
        }
        Some(texts)
    }

    /// The points with a look or a label of their own.
    fn points(&mut self, e: &Element) -> Vec<Point> {
        let mut points: std::collections::BTreeMap<u32, Point> = std::collections::BTreeMap::new();
        let mut point = |e: &Element, change: &mut dyn FnMut(&mut Point)| {
            let own = e.child("c:idx").and_then(|e| e.attr("val"));
            if let Some(index) = own.and_then(|own| own.trim().parse().ok()) {
                let point = points.entry(index).or_default();
                point.index = index;
                change(point);
            }
        };
        for own in e.children_named("c:dPt") {
            let look = self.look(own.child("c:spPr"));
            point(own, &mut |point| {
                point.look = look.clone();
                point.explosion = explosion(own);
            });
        }
        let labels = e.child("c:dLbls");
        for own in labels.iter().flat_map(|e| e.children_named("c:dLbl")) {
            let labels = self.labels(own).unwrap_or_default();
            point(own, &mut |point| point.labels = Some(labels.clone()));
        }
        points.into_values().collect()
    }

    /// The labels of a series or of a point; none when they do not show.
    fn labels(&mut self, e: &Element) -> Option<Labels> {
        if on(e, "c:delete", false) {
            return None;
        }
        let labels = Labels {
            value: on(e, "c:showVal", false),
            category: on(e, "c:showCatName", false),
            series: on(e, "c:showSerName", false),
            percent: on(e, "c:showPercent", false),
            size: on(e, "c:showBubbleSize", false),
            place: match val(e, "c:dLblPos") {
                Some("ctr") => Some(Place::Center),
                Some("inEnd") => Some(Place::InsideEnd),
                Some("inBase") => Some(Place::InsideBase),
                Some("outEnd") => Some(Place::OutsideEnd),
                Some("t") => Some(Place::Above),
                Some("b") => Some(Place::Below),
                Some("l") => Some(Place::Left),
                Some("r") => Some(Place::Right),
                _ => None,
            },
            code: code(e),
            text: self.text(e.child("c:txPr")),
        };
        labels.show().then_some(labels)
    }

    fn marker(&mut self, e: &Element) -> Marker {
        Marker {
            symbol: match val(e, "c:symbol") {
                Some("none") => None,
                Some("circle" | "dot") => Some(Symbol::Circle),
                Some("square" | "dash" | "picture") => Some(Symbol::Square),
                Some("diamond") => Some(Symbol::Diamond),
                Some("triangle") => Some(Symbol::Triangle),
                // The crosses and the star are not among those of Desk.
                _ => Some(Symbol::Automatic),
            },
            size: whole_number(e, "c:size").map(|size| size.clamp(2, 72) as u8),
            look: self.look(e.child("c:spPr")),
        }
    }

    fn trend(&mut self, e: &Element) -> Trend {
        Trend {
            kind: match val(e, "c:trendlineType") {
                Some("log") => TrendKind::Logarithmic,
                Some("poly") => TrendKind::Polynomial(
                    whole_number(e, "c:order").map_or(2, |order| order.clamp(2, 6) as u8),
                ),
                Some("power") => TrendKind::Power,
                Some("exp") => TrendKind::Exponential,
                Some("movingAvg") => TrendKind::MovingAverage(
                    whole_number(e, "c:period").map_or(2, |points| points.clamp(2, 255) as u16),
                ),
                _ => TrendKind::Linear,
            },
            name: e.child("c:name").map(Element::text),
            look: self.look(e.child("c:spPr")),
            equation: on(e, "c:dispEq", false),
            r_squared: on(e, "c:dispRSqr", false),
        }
    }

    fn errors(&mut self, e: &Element) -> Option<Errors> {
        let value = number(e, "c:val");
        let sides = val(e, "c:errBarType");
        Some(Errors {
            along_x: val(e, "c:errDir") == Some("x"),
            over: sides != Some("minus"),
            under: sides != Some("plus"),
            amount: match val(e, "c:errValType") {
                Some("percentage") => ErrorAmount::Percent(value?),
                Some("stdDev") => ErrorAmount::Deviations(value.unwrap_or(1.0)),
                Some("stdErr") => ErrorAmount::StandardError,
                Some("cust") => {
                    let mut side = |name| match e.child(name) {
                        Some(e) => self.values(cached(e)),
                        None => Some(Vec::new()),
                    };
                    ErrorAmount::Each(side("c:plus")?, side("c:minus")?)
                }
                _ => ErrorAmount::Fixed(value?),
            },
            ends: !on(e, "c:noEndCap", false),
            look: self.look(e.child("c:spPr")),
        })
    }

    fn axis(&mut self, e: &Element, kind: AxisKind) -> Axis {
        let id = |name| val(e, name).and_then(|id| id.parse().ok()).unwrap_or(0);
        let scaling = e.child("c:scaling");
        let scale = |name| scaling.and_then(|scaling| number(scaling, name));
        let marks = |name, without| match val(e, name) {
            Some("in") => Marks::In,
            Some("out") => Marks::Out,
            Some("cross") => Marks::Cross,
            Some(_) => Marks::None,
            None => without,
        };
        let mut grid = |name: &str| e.child(name).map(|grid| self.look(grid.child("c:spPr")));
        let (major, minor_grid) = (grid("c:majorGridlines"), grid("c:minorGridlines"));
        Axis {
            id: id("c:axId"),
            cross: id("c:crossAx"),
            at_end: val(e, "c:crosses") == Some("max"),
            kind,
            side: match val(e, "c:axPos") {
                Some("r") => Side::Right,
                Some("t") => Side::Top,
                Some("b") => Side::Bottom,
                _ => Side::Left,
            },
            hidden: on(e, "c:delete", false),
            reversed: scaling.and_then(|s| val(s, "c:orientation")) == Some("maxMin"),
            log: scale("c:logBase").filter(|base| *base > 1.0),
            min: scale("c:min"),
            max: scale("c:max"),
            major: number(e, "c:majorUnit").filter(|step| *step > 0.0),
            minor: number(e, "c:minorUnit").filter(|step| *step > 0.0),
            grid: major,
            minor_grid,
            title: (e.child("c:title").map(|title| self.title(title)))
                .filter(|title| !title.words.is_empty()),
            code: code(e),
            marks: marks("c:majorTickMark", Marks::Cross),
            minor_marks: marks("c:minorTickMark", Marks::None),
            labels: val(e, "c:tickLblPos") != Some("none"),
            look: self.look(e.child("c:spPr")),
            text: self.text(e.child("c:txPr")),
            every: whole_number(e, "c:tickLblSkip").map(|every| every.max(1) as u32),
            on_marks: val(e, "c:crossBetween") == Some("midCat"),
        }
    }

    fn title(&mut self, e: &Element) -> Title {
        let own = e.child("c:tx");
        let rich = own.and_then(|own| own.child("c:rich"));
        let words = match (rich, own) {
            (Some(rich), _) => {
                let lines = rich.children_named("a:p").map(|line| {
                    let runs = line.elements().filter(|e| e.is("a:r") || e.is("a:fld"));
                    runs.filter_map(|run| run.child("a:t").map(Element::text))
                        .collect::<String>()
                });
                lines.collect::<Vec<_>>().join("\n")
            }
            (None, Some(own)) => {
                let texts = cached(own).points.into_iter().map(|(_, text)| text);
                texts.collect::<Vec<_>>().join(" ")
            }
            (None, None) => String::new(),
        };
        Title {
            words: words.trim().to_owned(),
            text: self.text(rich.or(e.child("c:txPr"))),
            look: self.look(e.child("c:spPr")),
        }
    }

    /// The look of the text of a `c:txPr` or a `c:rich`: that of its first
    /// paragraph, and that of its first words over it.
    fn text(&mut self, e: Option<&Element>) -> TextLook {
        let Some(e) = e else {
            return TextLook::default();
        };
        let line = e.child("a:p");
        let whole = line.and_then(|line| line.child("a:pPr")?.child("a:defRPr"));
        let first = line.and_then(|line| line.child("a:r")?.child("a:rPr"));
        let says = |name: &str| {
            let of = |e: Option<&Element>| e.and_then(|e| e.attr(name).map(str::to_owned));
            of(first).or_else(|| of(whole))
        };
        let flag = |name| says(name).map(|own| matches!(own.trim(), "1" | "true"));
        let color = |e: Option<&Element>| self.around.theme.fill_in(e?).flatten();
        let font = |e: Option<&Element>| {
            let own = e?.child("a:latin")?.attr("typeface")?.trim();
            // Those that start so are the fonts of the theme.
            (!own.is_empty() && !own.starts_with('+')).then(|| own.chars().take(MAX_FONT).collect())
        };
        TextLook {
            font: font(first).or_else(|| font(whole)),
            size: says("sz")
                .and_then(|size| finite(&size))
                .map(|size| size.clamp(100.0, 400_000.0) as u32),
            bold: flag("b"),
            italic: flag("i"),
            underline: says("u").map(|own| own != "none"),
            strike: says("strike").map(|own| own != "noStrike"),
            color: color(first).or_else(|| color(whole)),
            rotation: (e.child("a:bodyPr"))
                .and_then(|body| attribute(body, "rot"))
                // This one says that the program chooses.
                .filter(|angle| *angle != -60_000_000),
        }
    }

    fn look(&mut self, e: Option<&Element>) -> Look {
        let Some(e) = e else {
            return Look::default();
        };
        let line = e.child("a:ln").and_then(|line| {
            let color = match self.fill(line) {
                Some(Fill::None) => return Some(None),
                Some(Fill::Solid(color)) => color,
                Some(Fill::Gradient { stops, .. }) => stops.first()?.1,
                Some(Fill::Picture { .. }) | None => return None,
            };
            let dash = match line.child("a:prstDash").and_then(|dash| dash.attr("val")) {
                None | Some("solid") => Dash::Solid,
                Some("dot" | "sysDot") => Dash::Dot,
                Some(_) => Dash::Dash,
            };
            Some(Some(Stroke {
                color,
                width: attribute(line, "w").unwrap_or(9_525).clamp(0, 20_116_800),
                dash,
            }))
        });
        let shadow = e.child("a:effectLst").and_then(|e| e.child("a:outerShdw"));
        let shadow = shadow.and_then(|e| {
            let far = |name| attribute(e, name).unwrap_or(0).clamp(0, 1 << 30);
            Some(Shadow {
                color: e.elements().find_map(|color| self.paint(color))?,
                blur: far("blurRad"),
                distance: far("dist"),
                direction: far("dir"),
            })
        });
        Look {
            fill: self.fill(e),
            line,
            shadow,
        }
    }

    /// A color element with how opaque it is.
    fn paint(&self, e: &Element) -> Option<Paint> {
        let color = self.around.theme.color(e)?;
        let alpha = e.child("a:alpha").and_then(|alpha| share(alpha, "val"));
        Some((color, alpha.unwrap_or(OPAQUE).min(OPAQUE)))
    }

    /// The fill among the children of an element; none when it says nothing.
    fn fill(&mut self, e: &Element) -> Option<Fill> {
        for fill in e.elements() {
            match fill.name.as_str() {
                "a:noFill" => return Some(Fill::None),
                "a:solidFill" => {
                    let color = fill.elements().find_map(|color| self.paint(color));
                    return color.map(Fill::Solid);
                }
                // The color behind a pattern is lost.
                "a:pattFill" => {
                    let color = fill.child("a:fgClr");
                    let color = color.and_then(|c| c.elements().find_map(|c| self.paint(c)));
                    return color.map(Fill::Solid);
                }
                "a:gradFill" => {
                    let stops = fill.child("a:gsLst");
                    let stops = stops.iter().flat_map(|stops| stops.children_named("a:gs"));
                    let mut stops: Vec<_> = stops
                        .take(MAX_STOPS)
                        .filter_map(|stop| {
                            let color = stop.elements().find_map(|color| self.paint(color))?;
                            Some((share(stop, "pos").unwrap_or(0).min(OPAQUE), color))
                        })
                        .collect();
                    stops.sort_by_key(|(at, _)| *at);
                    let side = |name| {
                        let path = fill.child("a:path")?.child("a:fillToRect")?;
                        Some(share(path, name).unwrap_or(0).min(OPAQUE))
                    };
                    let way = match fill.child("a:path") {
                        Some(_) => GradientWay::Point(
                            side("l").unwrap_or(OPAQUE / 2),
                            side("t").unwrap_or(OPAQUE / 2),
                        ),
                        None => GradientWay::Line(
                            (fill.child("a:lin"))
                                .and_then(|line| attribute(line, "ang"))
                                .map_or(0, |angle| angle.rem_euclid(21_600_000)),
                        ),
                    };
                    return match &stops[..] {
                        [] => None,
                        [(_, color)] => Some(Fill::Solid(*color)),
                        _ => Some(Fill::Gradient { stops, way }),
                    };
                }
                "a:blipFill" => {
                    let blip = fill.child("a:blip")?;
                    let media = (self.around.media)(blip.attr("r:embed")?)?;
                    let faint = blip.child("a:alphaModFix");
                    return Some(Fill::Picture {
                        media,
                        fit: match fill.child("a:tile") {
                            Some(tile) => PictureFit::Tile(share(tile, "sx").unwrap_or(OPAQUE)),
                            None => PictureFit::Stretch,
                        },
                        opacity: faint
                            .and_then(|faint| share(faint, "amt"))
                            .map_or(OPAQUE, |share| share.min(OPAQUE)),
                    });
                }
                _ => {}
            }
        }
        None
    }
}

fn explosion(e: &Element) -> Option<u16> {
    whole_number(e, "c:explosion").map(|far| far.clamp(0, 400) as u16)
}

/// The code of the format of the numbers of an axis or of labels, when they do
/// not take that of the values.
fn code(e: &Element) -> Option<String> {
    let format = e.child("c:numFmt")?;
    let linked = matches!(format.attr("sourceLinked"), Some("1" | "true"));
    let code = format.attr("formatCode").filter(|_| !linked)?;
    Some(code.to_owned())
}

/// What an element that names cells keeps of them, or the list in their place.
/// Of categories in levels it is the one next to the axis.
fn cached(e: &Element) -> Cached {
    let mut out = Cached {
        points: Vec::new(),
        code: None,
        numbers: false,
    };
    let from = e.elements().find_map(|e| match e.name.as_str() {
        "c:strRef" => e.child("c:strCache"),
        "c:numRef" => e.child("c:numCache"),
        "c:multiLvlStrRef" => e.child("c:multiLvlStrCache")?.child("c:lvl"),
        "c:strLit" | "c:numLit" => Some(e),
        _ => None,
    });
    let Some(from) = from else {
        return out;
    };
    out.numbers = from.is("c:numCache") || from.is("c:numLit");
    out.code = from.child("c:formatCode").map(Element::text);
    let points = from.children_named("c:pt");
    out.points = points
        .filter_map(|point| Some((index(point)?, point.child("c:v")?.text())))
        .collect();
    out
}

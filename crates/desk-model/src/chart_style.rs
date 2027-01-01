// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The chart styles of a document: the looks that the Chart button shows when
//! inserting a chart and the Chart tab of the Format pane shows for the
//! selected one (W080, T127). A new document has twelve. Create Style adds the
//! look of a chart after them, and Copy and Paste Style pass the look of one
//! chart to another.
//!
//! A chart remembers the name of the style that it was given, so that the
//! style can be given again, or take the look that the chart has now. The other
//! charts of a style do not change with it, as in Numbers 16.0.

use std::sync::Arc;

use crate::error::ModelError;
use crate::id::NodeId;
use crate::object::ObjectKind;
use crate::table_style::unused_name;
use crate::transaction::Edit;
use desk_chart::{Chart, ChartLook, Collection, SeriesFill, darker};

/// The fills of the styles of a new document.
const FILLS: usize = 8;

/// A look of charts, with its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChartStyle {
    /// The name, which no other style of the document has.
    pub name: Arc<str>,
    /// The look.
    pub look: ChartLook,
}

impl ChartStyle {
    /// The twelve styles of a new document, in two pages: the colors of new
    /// charts, starting from each of the first six, and then other fills.
    pub fn library() -> Vec<Self> {
        const COLORS: [&str; 6] = ["Blue", "Green", "Yellow", "Orange", "Red", "Purple"];
        let dark = |fill: SeriesFill| match fill {
            SeriesFill::Color(color) => SeriesFill::Color(darker(color)),
            SeriesFill::Gradient(light, color) => {
                SeriesFill::Gradient(darker(light), darker(color))
            }
            fill => fill,
        };
        let of = |name: &str, fill: &dyn Fn(usize) -> SeriesFill| {
            let look = ChartLook::of_fills((0..FILLS).map(fill).collect())?;
            let name = name.into();
            Some(Self { name, look })
        };
        let colors = COLORS.iter().enumerate();
        let colors = colors.map(|(from, name)| of(name, &|n| Collection::Default.fill(from + n)));
        let others = [
            of("Pastel", &|n| Collection::Pastel.fill(n)),
            of("Dark", &|n| dark(Collection::Default.fill(n))),
            of("Gray", &|n| Collection::Gray.fill(n)),
            of("Gradients", &|n| Collection::Gradients.fill(n)),
            of("Dark Gradients", &|n| dark(Collection::Gradients.fill(n))),
            of("Textures", &|n| Collection::Textures.fill(n)),
        ];
        colors.chain(others).flatten().collect()
    }

    /// Gives a chart this look, with the name of the style.
    pub fn apply_to(&self, chart: &mut Chart) {
        self.look.apply_to(chart);
        chart.follows = Some(self.name.to_string());
    }
}

impl crate::Document {
    /// The chart styles, in the order of their pictures.
    pub fn chart_styles(&self) -> &[ChartStyle] {
        &self.text_settings().chart_styles
    }

    /// A chart style by its name.
    pub fn chart_style(&self, name: &str) -> Option<&ChartStyle> {
        self.chart_styles()
            .iter()
            .find(|style| &*style.name == name)
    }

    /// The style of a chart: the one that it was given, or else the first with
    /// its look.
    pub fn chart_style_of(&self, chart: &Chart) -> Option<&ChartStyle> {
        let given = chart.follows.as_ref();
        let given = given.and_then(|name| self.chart_style(name));
        given.or_else(|| {
            let mut all = self.chart_styles().iter();
            all.find(|style| style.look.fits(chart))
        })
    }
}

impl Edit {
    /// Sets the chart styles.
    pub fn set_chart_styles(&mut self, styles: Vec<ChartStyle>) -> Result<(), ModelError> {
        let settings = crate::TextSettings {
            chart_styles: styles,
            ..self.document().text_settings().clone()
        };
        self.set_text_settings(settings)
    }

    /// Changes a chart, unless it is locked. Nothing when `id` is no chart.
    fn dress_chart(
        &mut self,
        id: NodeId,
        change: impl FnOnce(&mut Chart),
    ) -> Result<(), ModelError> {
        let object = self.document().objects().get(id);
        let Some(mut object) = object.filter(|object| !object.locked).cloned() else {
            return Ok(());
        };
        if let ObjectKind::Chart(chart) = &mut object.kind {
            change(Arc::make_mut(chart));
            self.replace_object(object)?;
        }
        Ok(())
    }

    /// Gives charts a look, keeping their data. Locked charts and other
    /// objects stay as they are.
    pub fn apply_chart_style(
        &mut self,
        ids: &[NodeId],
        style: &ChartStyle,
    ) -> Result<(), ModelError> {
        for id in ids {
            self.dress_chart(*id, |chart| style.apply_to(chart))?;
        }
        Ok(())
    }

    /// The place of a chart style.
    fn chart_style_at(&self, name: &str) -> Result<usize, ModelError> {
        let mut all = self.document().chart_styles().iter();
        let at = all.position(|style| &*style.name == name);
        at.ok_or_else(|| ModelError::UnknownChartStyle(name.to_owned()))
    }

    /// Adds a chart style with a look, after the others. Its name is `name`
    /// with the first number for `{number}` that no other style has, as "Chart
    /// Style 1", or with a number at its end when it has no `{number}` and is
    /// taken.
    pub fn add_chart_style(&mut self, name: &str, look: ChartLook) -> Result<Arc<str>, ModelError> {
        let name = unused_name(name, |name| self.document().chart_style(name).is_some());
        let mut styles = self.document().chart_styles().to_vec();
        styles.push(ChartStyle {
            name: name.clone(),
            look,
        });
        self.set_chart_styles(styles)?;
        Ok(name)
    }

    /// Adds a chart style with the look of a chart, which has it from then on.
    pub fn create_chart_style(
        &mut self,
        id: NodeId,
        name: &str,
        look: ChartLook,
    ) -> Result<(), ModelError> {
        let name = self.add_chart_style(name, look)?;
        self.dress_chart(id, |chart| chart.follows = Some(name.to_string()))
    }

    /// Gives a chart style the look of a chart, which has it from then on, as
    /// Redefine Style from Selection. The other charts stay as they are.
    pub fn redefine_chart_style(
        &mut self,
        id: NodeId,
        name: &str,
        look: ChartLook,
    ) -> Result<(), ModelError> {
        let at = self.chart_style_at(name)?;
        let mut styles = self.document().chart_styles().to_vec();
        styles[at].look = look;
        self.set_chart_styles(styles)?;
        self.dress_chart(id, |chart| chart.follows = Some(name.to_owned()))
    }

    /// Moves the picture of a chart style to a place among the others, as a
    /// drag does.
    pub fn move_chart_style(&mut self, name: &str, to: usize) -> Result<(), ModelError> {
        let from = self.chart_style_at(name)?;
        let mut styles = self.document().chart_styles().to_vec();
        let style = styles.remove(from);
        styles.insert(to.min(styles.len()), style);
        self.set_chart_styles(styles)
    }

    /// Takes out a chart style; the charts keep their look. The last one stays,
    /// as new charts take it.
    pub fn delete_chart_style(&mut self, name: &str) -> Result<(), ModelError> {
        let at = self.chart_style_at(name)?;
        let mut styles = self.document().chart_styles().to_vec();
        if styles.len() > 1 {
            styles.remove(at);
        }
        self.set_chart_styles(styles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{Frame, Object};
    use crate::{Document, Editor};
    use desk_chart::ChartKind;

    fn chart_of(editor: &Editor, id: NodeId) -> Chart {
        match &editor.document().objects().get(id).unwrap().kind {
            ObjectKind::Chart(c) => (**c).clone(),
            _ => unreachable!(),
        }
    }

    /// A name without the place of the number gets the number at its end when
    /// another style has it, and the search ends.
    #[test]
    fn w080_a_name_without_a_number_is_made_unique() {
        let mut editor = Editor::new(Document::new_word_processing());
        let look = editor.document().chart_styles()[0].look.clone();
        let mut add = |name: &str| {
            let add = |edit: &mut Edit| edit.add_chart_style(name, look.clone());
            editor.edit("Create Style", add).unwrap().to_string()
        };
        assert_eq!(
            ["Harvest"; 3].map(&mut add),
            ["Harvest", "Harvest 1", "Harvest 2"]
        );
        assert_eq!(["Own {number}"; 2].map(&mut add), ["Own 1", "Own 2"]);
    }

    #[test]
    fn w080_charts_take_chart_styles() {
        let mut editor = Editor::new(Document::new_word_processing());
        let styles = editor.document().chart_styles().to_vec();
        let fits = |style: &ChartStyle, chart: &Chart| style.look.fits(chart);
        assert_eq!(styles.len(), 12);
        for (n, style) in styles.iter().enumerate() {
            assert!(!styles[..n].iter().any(|own| own.name == style.name));
        }
        let add = |editor: &mut Editor, kind| {
            editor
                .edit("Insert Chart", |edit| {
                    let id = edit.new_id();
                    edit.add_object(Object::new(
                        id,
                        ObjectKind::Chart(Arc::new(Chart::new(kind))),
                        Frame::from_pt(0.0, 0.0, 216.0, 160.0),
                    ))?;
                    Ok(id)
                })
                .unwrap()
        };
        let (a, b) = (
            add(&mut editor, ChartKind::ALL[0]),
            add(&mut editor, ChartKind::ALL[1]),
        );
        // A new chart has the look of the first style.
        assert!(fits(&styles[0], &chart_of(&editor, a)));
        assert!(!fits(&styles[1], &chart_of(&editor, a)));
        let of = |editor: &Editor, id| {
            let document = editor.document();
            let style = document.chart_style_of(&chart_of(editor, id));
            style.map(|style| style.name.to_string())
        };
        assert_eq!(of(&editor, a).as_deref(), Some("Blue"));
        // Applying another gives its fills to every series and keeps the data.
        let before = chart_of(&editor, a);
        editor
            .edit("Chart Style", |e| e.apply_chart_style(&[a], &styles[6]))
            .unwrap();
        let after = chart_of(&editor, a);
        assert!(fits(&styles[6], &after));
        assert_eq!(after.data, before.data);
        assert_eq!(after.kind, before.kind);
        assert_eq!(after.follows.as_deref(), Some("Pastel"));
        // Create Style adds the look of a chart after the others.
        let mut bold = chart_of(&editor, b);
        bold.text.bold = true;
        let look = ChartLook::of(&bold);
        let name = "Chart Style {number}";
        for _ in 0..2 {
            let look = look.clone();
            editor
                .edit("Create Style", |e| e.create_chart_style(b, name, look))
                .unwrap();
        }
        assert_eq!(of(&editor, b).as_deref(), Some("Chart Style 2"));
        assert_eq!(editor.document().chart_styles()[12].look, look);
        // Deleted, it leaves the chart its look, which is that of another.
        editor
            .edit("Delete", |e| e.delete_chart_style("Chart Style 2"))
            .unwrap();
        assert_eq!(editor.document().chart_styles().len(), 13);
        assert_eq!(of(&editor, b).as_deref(), Some("Blue"));
        editor.undo().unwrap();
        assert_eq!(editor.document().chart_styles().len(), 14);
    }

    /// T127, S133, C5-chart-styles AC-5 to AC-7.
    #[test]
    fn t127_s133_a_style_is_redefined_and_moved() {
        let mut editor = Editor::new(Document::new_word_processing());
        let mut add = || {
            let add = |edit: &mut Edit| {
                let id = edit.new_id();
                let kind = ObjectKind::Chart(Arc::new(Chart::new(ChartKind::Pie)));
                let frame = Frame::from_pt(0.0, 0.0, 216.0, 160.0);
                edit.add_object(Object::new(id, kind, frame))?;
                let style = edit.document().chart_styles()[1].clone();
                edit.apply_chart_style(&[id], &style)?;
                Ok(id)
            };
            editor.edit("Insert Chart", add).unwrap()
        };
        let (a, b) = (add(), add());
        let mut look = ChartLook::of(&chart_of(&editor, a));
        look.set_fills(&[Collection::Gray.fill(0)]);
        let other = chart_of(&editor, b);
        let redefine = |e: &mut Edit| e.redefine_chart_style(a, "Green", look.clone());
        editor.edit("Redefine", redefine).unwrap();
        assert_eq!(editor.document().chart_styles()[1].look, look);
        assert_eq!(chart_of(&editor, b), other, "the others stay");
        // It still has the name, and is told from the style that changed.
        let style = editor.document().chart_style_of(&other).cloned().unwrap();
        assert!(&*style.name == "Green" && !style.look.fits(&other));

        editor
            .edit("Move", |e| e.move_chart_style("Green", 11))
            .unwrap();
        assert_eq!(&*editor.document().chart_styles()[11].name, "Green");
        let unknown = editor.edit("Move", |e| e.move_chart_style("Teal", 0));
        assert!(unknown.is_err());
        for _ in 0..12 {
            let first = editor.document().chart_styles()[0].name.clone();
            editor
                .edit("Delete", |e| e.delete_chart_style(&first))
                .unwrap();
        }
        assert_eq!(editor.document().chart_styles().len(), 1, "one stays");
    }

    #[test]
    fn b013_a_chart_style_sets_the_text_of_every_part() {
        let mut chart = Chart::new(ChartKind::Column);
        let style = ChartStyle::library()[0].clone();
        assert!(style.look.fits(&chart));
        chart.change_text(desk_chart::ChartPart::Title, |t| {
            t.font = "Cantarell".into()
        });
        assert!(!style.look.fits(&chart));
        style.apply_to(&mut chart);
        assert!(!chart.has_part_text());
        assert!(style.look.fits(&chart));
    }
}

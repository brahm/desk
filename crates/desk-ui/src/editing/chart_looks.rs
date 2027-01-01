// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The chart styles of the selected chart (W080, T127): giving it a style, and
//! the commands on the styles. Copy and Paste Chart Style are in
//! `copied_looks.rs`.

use std::sync::Arc;

use desk_model::chart::{Chart, ChartLook, SeriesFill, lighter};
use desk_model::{ChartStyle, NodeId, Picture};

use super::TextEditor;

/// How many colors a style made from an image has.
const COLORS: usize = 6;

/// The series whose looks a chart style takes from a chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LooksOf {
    /// All of them, also those that the chart would have with more data.
    All,
    /// Those that the chart draws.
    Shown,
}

impl LooksOf {
    fn look(self, chart: &Chart) -> ChartLook {
        match self {
            Self::All => ChartLook::of(chart),
            Self::Shown => ChartLook::of_shown(chart),
        }
    }
}

impl TextEditor {
    /// The chart styles of the document, in order.
    pub fn chart_styles(&self) -> Vec<ChartStyle> {
        self.document().chart_styles().to_vec()
    }

    /// The style of the selected chart, and whether the chart looks otherwise.
    pub fn current_chart_style(&self) -> Option<(ChartStyle, bool)> {
        let chart = self.selected_chart()?;
        let document = self.document();
        let style = document.chart_style_of(&chart)?;
        Some((style.clone(), !style.look.fits(&chart)))
    }

    /// Gives the selected chart the look of a chart style.
    pub fn apply_chart_style(&self, name: &str) {
        let Some(style) = self.document().chart_style(name).cloned() else {
            return;
        };
        self.change_chart("Chart Style", |chart| style.apply_to(chart));
    }

    /// The selected chart with its id.
    fn chart_to_keep(&self) -> Option<(NodeId, Arc<Chart>)> {
        let chart = self.selected_chart()?;
        Some((*self.selected_objects().first()?, chart))
    }

    /// Adds a chart style with the look of the selected chart after the others,
    /// as Create Style does.
    pub fn create_chart_style(&self, of: LooksOf) {
        let Some((id, chart)) = self.chart_to_keep() else {
            return;
        };
        let name = crate::i18n::tr("Chart Style {number}");
        self.arrange_objects("Create Chart Style", |edit, _| {
            edit.create_chart_style(id, &name, of.look(&chart))?;
            Ok(None)
        });
    }

    /// Gives a chart style the look of the selected chart, as Redefine Style
    /// from Selection does. The other charts stay as they are.
    pub fn redefine_chart_style(&self, name: &str, of: LooksOf) {
        let Some((id, chart)) = self.chart_to_keep() else {
            return;
        };
        self.arrange_objects("Update Style", |edit, _| {
            edit.redefine_chart_style(id, name, of.look(&chart))?;
            Ok(None)
        });
    }

    /// Makes a chart style like another in the colors of an image, as Create
    /// Style from Image of Numbers 16.0 (NS-1729): the ones most seen in it,
    /// and lighter ones of them when it has few. False when it has no color.
    pub fn chart_style_from_image(&self, like: &str, picture: &Picture) -> bool {
        let mut colors = crate::bullet_pictures::main_colors(picture, COLORS);
        let Some(mut look) = self.document().chart_style(like).map(|s| s.look.clone()) else {
            return false;
        };
        if colors.is_empty() {
            return false;
        }
        for n in 0..COLORS - colors.len() {
            colors.push(lighter(colors[n]));
        }
        let fills: Vec<SeriesFill> = colors.into_iter().map(SeriesFill::Color).collect();
        look.set_fills(&fills);
        let name = crate::i18n::tr("Chart Style {number}");
        self.change_document("New Style", |edit| edit.add_chart_style(&name, look))
            .is_some()
    }

    /// Moves the sample of a chart style to a place among the others.
    pub fn move_chart_style(&self, name: &str, to: usize) {
        self.change_document("Move", |edit| edit.move_chart_style(name, to));
    }

    /// Deletes a chart style; the charts keep their look. The last one stays.
    pub fn delete_chart_style(&self, name: &str) {
        self.change_document("Delete Style", |edit| edit.delete_chart_style(name));
    }
}

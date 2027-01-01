// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chart model and drawing, including 3D charts.
//!
//! A chart keeps its own data, as the Chart Data Editor of iWork shows it,
//! and draws itself as shapes and lines of text in its frame, which the
//! display list of `desk-render` turns into what a page draws. The crate
//! does not depend on the document model, which holds charts.

mod cells;
mod draw;
mod look;
mod model;
mod sample;
mod stats;

pub use cells::{ChartCells, SeriesCells};
pub use draw::{
    Align, Controls, Drawing, Element, Hit, Mark, Measure, PathOp, RADAR_OPACITY, axis_limits,
    axis_values, draw, rough_width,
};
pub use look::ChartLook;
pub use model::{
    AxisId, AxisSide, BarShape, CategoryAxis, Chart, ChartData, ChartKind, ChartLine, ChartPart,
    ChartText, ChartTitle, Collection, DEFAULT_SHADOW, DataLink, DataSetName, ErrorAmount,
    ErrorBars, ErrorDirection, Interactive, LabelPosition, LeaderLines, LegendLook, Lighting,
    NumberStyle, PieOptions, PointPlace, PointValue, RadarOptions, RadarStyle, ReferenceKind,
    ReferenceLine, Scale, Scene, SeriesFill, SeriesKind, SeriesStyle, SummaryLabels, Symbol,
    Texture, TickPlace, TrendKind, Trendline, ValueAxis, ValueLabels, darker, lighter,
};
pub use stats::{Fit, error_lengths, fit, moving_average};

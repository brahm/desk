// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The clusters of a shaped paragraph and what is measured of them, which
//! says how wide a line is and where it may end.

use std::collections::HashMap;
use std::ops::Range;

use desk_model::LINE_BREAK;
use icu_segmenter::LineSegmenter;
use icu_segmenter::options::LineBreakOptions;
use parley::{FontData, Layout, PositionedLayoutItem};

use crate::input::{ObjectBox, ParagraphText};
use crate::layout::{SOFT_HYPHEN, TextSystem};
use crate::metrics::{RunBox, ScreenLine, run_box, screen_line};
use crate::tabs::{Piece, TabRuler};

/// A shaped cluster of the unbroken paragraph: where it starts, how wide
/// it is and which shaped run it came from.
pub(crate) struct Cluster {
    pub(crate) start: usize,
    pub(crate) advance: f32,
    pub(crate) run: usize,
    /// How it kerns with a space after it, when a tab or the end of the
    /// paragraph follows it (step 19n of W1).
    pub(crate) kern: f32,
}

/// A paragraph as shaped on one line, or one line for each manual line
/// break: its runs, its clusters and how wide they are.
pub(crate) struct Measured<'a> {
    pub(crate) source: &'a str,
    /// The font of each run and its size.
    pub(crate) runs: Vec<(FontData, f32)>,
    /// The tracking of each run, in points after each of its letters.
    pub(crate) tracking: Vec<f32>,
    /// The box of each run, rounded as the line heights are.
    pub(crate) boxes: Vec<RunBox>,
    /// Whether each run is an object in the text.
    pub(crate) objects: Vec<bool>,
    /// The box of the text of each run: for an object, of the text it
    /// stands in.
    pub(crate) text_boxes: Vec<RunBox>,
    /// In Screen View, the part of a single line of each run that line
    /// spacing scales and its leading, as Pages 15.4 rounds them on
    /// the screen (step 19i of W1); none for an object.
    pub(crate) screen_lines: Vec<Option<ScreenLine>>,
    pub(crate) clusters: Vec<Cluster>,
    /// The advances of the clusters summed from the start, so that the
    /// width of a line is found at once for each place it may end: a
    /// line of thousands of words, in a tiny font, was summed again for
    /// each of them.
    sums: Vec<f64>,
    pub(crate) has_tabs: bool,
}

/// The hyphen drawn at the end of a line, in its font, and its advance.
#[derive(Clone)]
pub(crate) struct Hyphen {
    pub(crate) font: FontData,
    pub(crate) size: f32,
    pub(crate) glyph: u32,
    pub(crate) advance: f32,
}

impl<'a> Measured<'a> {
    pub(crate) fn new(
        system: &mut TextSystem,
        text: &'a ParagraphText,
        layout: &mut Layout<u32>,
    ) -> Self {
        let source = text.text();
        layout.break_all_lines(None);
        let mut runs: Vec<(FontData, f32)> = Vec::new();
        let mut brushes: Vec<u32> = Vec::new();
        let mut tracking: Vec<f32> = Vec::new();
        let mut boxes: Vec<RunBox> = Vec::new();
        let mut objects: Vec<bool> = Vec::new();
        let mut text_boxes: Vec<RunBox> = Vec::new();
        let zoom = text.screen().map(|screen| screen.zoom);
        let mut screen_lines: Vec<Option<ScreenLine>> = Vec::new();
        let mut clusters: Vec<Cluster> = Vec::new();
        for line in layout.lines() {
            // The first glyph run of each run of the line, and of each of
            // its formats.
            let mut first: HashMap<usize, usize> = HashMap::new();
            let mut formatted: HashMap<(usize, u16), usize> = HashMap::new();
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    runs.push((run.font().clone(), run.font_size()));
                    first.entry(run.index()).or_insert(brushes.len());
                    let format = (run.index(), glyph_run.style_index());
                    formatted.entry(format).or_insert(brushes.len());
                    let brush = glyph_run.style().brush;
                    brushes.push(brush);
                    let format = &text.formats()[brush as usize];
                    let object = text.object_box(brush).is_some();
                    tracking.push(if object {
                        0.0
                    } else {
                        format.tracking as f32 / 1000.0 * run.font_size()
                    });
                    objects.push(object);
                    screen_lines.push(match zoom {
                        Some(zoom) if !object => Some(screen_line(
                            format,
                            run.font_size(),
                            run.font_metrics(),
                            zoom,
                        )),
                        _ => None,
                    });
                    text_boxes.push(if object {
                        // Shaped tiny: measured at the size of its text.
                        let size = format.font_size.to_pt() as f32;
                        let k = size / run.font_size().max(f32::MIN_POSITIVE);
                        let metrics = run.font_metrics();
                        let scaled = parley::FontMetrics {
                            ascent: metrics.ascent * k,
                            descent: metrics.descent * k,
                            leading: metrics.leading * k,
                            ..*metrics
                        };
                        run_box(format, size, &scaled)
                    } else {
                        run_box(format, run.font_size(), run.font_metrics())
                    });
                    boxes.push(match text.object_box(brush) {
                        // An object stands on the baseline, and an equation
                        // shares it.
                        Some(ObjectBox { over, under, .. }) => RunBox {
                            over,
                            under,
                            leading: 0.0,
                            fixed: 0.0,
                            descent: 0.0,
                            rise: 0.0,
                        },
                        None => run_box(format, run.font_size(), run.font_metrics()),
                    });
                }
            }
            // Once for each run, however many glyph runs it is drawn in: a
            // paragraph whose words have a format each was read again for
            // each of them (S-037).
            for run in line.runs() {
                let Some(&first) = first.get(&run.index()) else {
                    continue;
                };
                clusters.extend(run.clusters().map(|cluster| {
                    let format = (run.index(), cluster.style_index());
                    Cluster {
                        start: cluster.text_range().start,
                        advance: cluster.advance(),
                        run: *formatted.get(&format).unwrap_or(&first),
                        kern: 0.0,
                    }
                }));
            }
        }
        clusters.sort_by_key(|c| c.start);
        clusters.dedup_by_key(|c| c.start);
        let has_tabs = source.contains('\t');
        if has_tabs {
            for i in 0..clusters.len() {
                let end = clusters.get(i + 1).map_or(source.len(), |c| c.start);
                let next = source[end..].chars().next();
                let run = clusters[i].run;
                if objects[run] || !matches!(next, None | Some('\t')) {
                    continue;
                }
                let Some(c) = source[clusters[i].start..end].chars().next_back() else {
                    continue;
                };
                if c == '\t' {
                    continue;
                }
                let format = text.formats()[brushes[run] as usize].clone();
                clusters[i].kern = system.space_kern(&format, c, runs[run].1);
            }
        }
        let sums = std::iter::once(0.0)
            .chain(clusters.iter().scan(0.0f64, |sum, c| {
                *sum += f64::from(c.advance);
                Some(*sum)
            }))
            .collect();
        Self {
            source,
            runs,
            tracking,
            boxes,
            objects,
            text_boxes,
            screen_lines,
            clusters,
            sums,
            has_tabs,
        }
    }

    /// Where a line may end, from the first place to the last.
    pub(crate) fn breaks(&self) -> Vec<usize> {
        // Pages '09 kept on a line the space that a font kerns with the
        // character before it, as Gill Sans does after a comma; Pages 15.4
        // lets it hang past the end of the line like any other space, so a
        // line only has to hold its text (DOC-05, B-021).
        let mut breaks: Vec<usize> = LineSegmenter::new_auto(LineBreakOptions::default())
            .segment_str(self.source)
            .filter(|&b| b > 0)
            .collect();
        // As in Pages, a line may break before an object in the text, even
        // with no space between it and a word (OBJ-18): an object too wide
        // for what is left of the line starts the next.
        breaks.extend(
            self.clusters
                .iter()
                .filter(|c| self.objects[c.run] && c.start > 0)
                .map(|c| c.start),
        );
        breaks.sort_unstable();
        breaks.dedup();
        breaks
    }

    /// The clusters that start from `a` to `b`.
    pub(crate) fn span(&self, a: usize, b: usize) -> &[Cluster] {
        let first = self.clusters.partition_point(|c| c.start < a);
        let last = self.clusters.partition_point(|c| c.start < b);
        &self.clusters[first..last]
    }

    /// Where the text from `a` to `b` ends without the spaces after it.
    pub(crate) fn trim(&self, a: usize, b: usize) -> usize {
        a + self.source[a..b]
            .trim_end_matches([' ', LINE_BREAK, '\t'])
            .len()
    }

    /// The hyphen drawn when a line ends at the soft hyphen before `b`.
    pub(crate) fn hyphen_at(&self, b: usize) -> Option<Hyphen> {
        if !self.source[..b].ends_with(SOFT_HYPHEN) {
            return None;
        }
        let run = self.span(0, b).last().map_or(0, |c| c.run);
        let (font, size) = self.runs.get(run)?.clone();
        let (glyph, advance) = hyphen_glyph(&font, size)?;
        Some(Hyphen {
            font,
            size,
            glyph,
            advance,
        })
    }

    /// Whether the line that ends at `b` ends at a manual line break.
    pub(crate) fn mandatory(&self, b: usize) -> bool {
        self.source[..b].ends_with(LINE_BREAK)
    }

    fn first_letter(&self, cluster: &Cluster) -> char {
        self.source[cluster.start..].chars().next().unwrap_or(' ')
    }

    pub(crate) fn piece(&self, cluster: &Cluster) -> Piece {
        let first = self.first_letter(cluster);
        Piece {
            tab: first == '\t',
            advance: cluster.advance,
            first,
            kern: cluster.kern,
        }
    }

    /// The width of the text from `a` to `b` on a line from `x` to
    /// `limit`, and how much wider its tabs are than as shaped.
    pub(crate) fn natural(
        &self,
        ruler: &TabRuler,
        (a, b): (usize, usize),
        x: f32,
        limit: f32,
    ) -> (f32, f32) {
        let end = self.trim(a, b);
        let hyphen = self.hyphen_at(b).map_or(0.0, |h| h.advance);
        if !self.has_tabs {
            let first = self.clusters.partition_point(|c| c.start < a);
            let last = self.clusters.partition_point(|c| c.start < end);
            let sum = self
                .sums
                .get(last)
                .zip(self.sums.get(first))
                .map_or(0.0, |(l, f)| l - f);
            return (sum as f32 + hyphen, 0.0);
        }
        let clusters = self.span(a, end);
        let (tabs, end) = ruler.lay(clusters.iter().map(|c| self.piece(c)), x, limit);
        let shaped: f32 = clusters
            .iter()
            .filter(|c| self.first_letter(c) == '\t')
            .map(|c| c.advance)
            .sum();
        let wider = tabs.iter().map(|t| t.width).sum::<f32>() - shaped;
        (end - x + hyphen, wider)
    }

    /// The same width for one end `b` after another, each past the one
    /// before: a line with tabs grows, and is not measured again from
    /// its start (S-013).
    pub(crate) fn growing(
        &self,
        ruler: &TabRuler,
        a: usize,
        x: f32,
        limit: f32,
    ) -> impl FnMut(usize) -> f32 {
        let mut line = ruler.line(x, limit);
        let mut rest = self.clusters[self.clusters.partition_point(|c| c.start < a)..].iter();
        move |b: usize| -> f32 {
            if !self.has_tabs {
                return self.natural(ruler, (a, b), x, limit).0;
            }
            let end = self.trim(a, b);
            let taken = rest.as_slice().partition_point(|c| c.start < end);
            rest.by_ref()
                .take(taken)
                .for_each(|c| line.push(self.piece(c)));
            line.end() - x + self.hyphen_at(b).map_or(0.0, |h| h.advance)
        }
    }

    /// The box that holds those of the runs of a line, or only of its
    /// objects.
    pub(crate) fn line_box(&self, line: Range<usize>, objects: bool) -> Option<RunBox> {
        self.span(line.start, line.end)
            .iter()
            .filter(|c| !objects || self.objects[c.run])
            .map(|c| self.boxes[c.run])
            .reduce(RunBox::max)
    }
}

/// The hyphen glyph of a font and its advance at a size.
fn hyphen_glyph(font: &FontData, size: f32) -> Option<(u32, f32)> {
    char_glyph(font, size, '-')
}

/// The glyph of a character in a font and its advance at a size.
pub(crate) fn char_glyph(font: &FontData, size: f32, c: char) -> Option<(u32, f32)> {
    use skrifa::MetadataProvider;
    use skrifa::instance::{LocationRef, Size};
    let font = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let id = font.charmap().map(c)?;
    let advance = font
        .glyph_metrics(Size::new(size), LocationRef::default())
        .advance_width(id)?;
    Some((id.to_u32(), advance))
}

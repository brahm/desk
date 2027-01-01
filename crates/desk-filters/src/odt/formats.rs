// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The looks of letters, paragraphs and pages, from ODF to the model and back.

use desk_model::{
    Alignment, Baseline, BorderSides, BorderStyle, Capitalization, CharAttrs, CharFormat,
    Direction, DropCap, DropCapShape, DropCapStyle, Fill, FontFeature, FontFeatures, FontWeight,
    ImageFill, Language, Length, Ligatures, LineColor, LineSpacing, LineStyle, ParaAttrs,
    ParaBorder, ParaFormat, Rgba, Shadow, Start, TabAlignment, TabLeader, TabStop, TabStops,
    TextOutline,
};
use desk_odf as odf;

use super::automatic::Gradients;
use super::objects;
use super::source::Source;

/// The size of superscripts and subscripts written, in percent. Desk
/// draws them at this size whatever a file says.
const SCRIPT_SCALE: f64 = 66.0;

pub(super) fn length(value: odf::Length) -> Length {
    Length::from_pt(value.0)
}

pub(super) fn odf_length(value: Length) -> odf::Length {
    odf::Length(value.to_pt())
}

fn line_style(line: odf::Line) -> LineStyle {
    match line {
        odf::Line::None => LineStyle::None,
        odf::Line::Single => LineStyle::Single,
        odf::Line::Double => LineStyle::Double,
    }
}

pub(super) fn rgba(color: odf::Color) -> Rgba {
    Rgba::rgb(color.r, color.g, color.b)
}

pub(super) fn odf_color(color: Rgba) -> odf::Color {
    odf::Color {
        r: color.r,
        g: color.g,
        b: color.b,
    }
}

/// The family of a font name as LibreOffice writes it, with the features
/// of the font after a colon, as in `Linux Libertine G:liga=0&smcp`, and
/// the ligatures and features it sets (FMT-08, FMT-09).
fn font_name(name: &str) -> (&str, Option<Ligatures>, Option<FontFeatures>) {
    let Some((family, settings)) = name.split_once(':') else {
        return (name, None, None);
    };
    let mut ligatures = None;
    let mut features = Vec::new();
    for setting in settings.split('&') {
        let (tag, value) = match setting.split_once('=') {
            Some((tag, value)) => (tag.trim(), value.trim().parse().unwrap_or(1)),
            None => (setting.trim(), 1),
        };
        match (tag, value) {
            ("liga", 0) => ligatures = Some(Ligatures::None),
            ("liga", _) => ligatures = ligatures.or(Some(Ligatures::Default)),
            ("dlig", v) if v > 0 => ligatures = Some(Ligatures::All),
            ("clig", _) | ("dlig", _) => {}
            _ => features.extend(FontFeature::new(tag, value)),
        }
    }
    let features = (!features.is_empty()).then(|| FontFeatures::new(features));
    (family, ligatures, features)
}

/// The font name of a family with ligatures and features, as LibreOffice
/// writes it.
fn odf_font_name(
    family: &str,
    ligatures: Option<Ligatures>,
    features: Option<&FontFeatures>,
) -> String {
    let mut settings: Vec<String> = match ligatures {
        Some(Ligatures::Default) => vec!["liga".into()],
        Some(Ligatures::None) => vec!["liga=0".into(), "clig=0".into()],
        Some(Ligatures::All) => vec!["dlig".into()],
        None => Vec::new(),
    };
    for feature in features.map(FontFeatures::features).unwrap_or_default() {
        settings.push(match feature.value {
            1 => feature.tag().to_owned(),
            v => format!("{}={v}", feature.tag()),
        });
    }
    if settings.is_empty() {
        family.to_owned()
    } else {
        format!("{family}:{}", settings.join("&"))
    }
}

/// A shadow from `fo:text-shadow`, with the opacity of
/// `desk:shadow-opacity`, opaque when the file has none.
pub(super) fn shadow(shadow: odf::TextShadow, opacity: Option<f64>) -> Option<Shadow> {
    let odf::TextShadow::Shadow {
        dx,
        dy,
        blur,
        color,
    } = shadow
    else {
        return None;
    };
    let angle = (-dy.0).atan2(dx.0).to_degrees().round() as i32;
    Some(Shadow {
        angle: angle.rem_euclid(360),
        offset: Length::from_pt(dx.0.hypot(dy.0)),
        blur: blur.map_or(Length::ZERO, length),
        opacity: opacity.map_or(100, |o| o.round().clamp(0.0, 100.0) as u8),
        color: color.map_or(Rgba::BLACK, rgba),
    })
}

pub(super) fn odf_shadow(shadow: Option<Shadow>) -> odf::TextShadow {
    match shadow {
        None => odf::TextShadow::None,
        Some(shadow) => {
            let (dx, dy) = shadow.displacement();
            odf::TextShadow::Shadow {
                dx: odf::Length(dx),
                dy: odf::Length(dy),
                blur: Some(odf_length(shadow.blur)),
                color: Some(odf_color(shadow.color)),
            }
        }
    }
}

pub(super) fn background(background: odf::Background) -> Option<Rgba> {
    match background {
        odf::Background::Transparent => None,
        odf::Background::Color(color) => Some(rgba(color)),
    }
}

fn odf_background(background: Option<Rgba>) -> odf::Background {
    background.map_or(odf::Background::Transparent, |c| {
        odf::Background::Color(odf_color(c))
    })
}

/// The character attributes of ODF text properties, whose text is
/// `size` points large. Font sizes in percent of the parent style are not
/// kept.
pub(super) fn char_attrs(source: &Source<'_>, t: &odf::TextProperties, size: f64) -> CharAttrs {
    let language = t.language.as_ref().map(|language| {
        // `zxx` is "no linguistic content", as Desk writes the undetermined
        // language.
        if language == "zxx" {
            return Language::undetermined();
        }
        let mut tag = language.clone();
        if let Some(script) = &t.script {
            tag.push('-');
            tag.push_str(script);
        }
        if let Some(country) = &t.country {
            tag.push('-');
            tag.push_str(country);
        }
        Language::new(&tag)
    });
    let capitalization = match (t.small_caps, t.transform) {
        (_, Some(odf::TextTransform::Uppercase)) => Some(Capitalization::AllCaps),
        (Some(true), _) => Some(Capitalization::SmallCaps),
        // `capitalize` is Start Case; `desk:title-case` makes it Title
        // Case (docs/odf-extensions.md).
        (_, Some(odf::TextTransform::Capitalize)) => Some(if t.title_case == Some(true) {
            Capitalization::Title
        } else {
            Capitalization::Start
        }),
        (Some(false), _) | (_, Some(odf::TextTransform::None | odf::TextTransform::Lowercase)) => {
            Some(Capitalization::None)
        }
        (None, None) => None,
    };
    let (family, ligatures, font_features) = match t.font_family.as_deref() {
        Some(name) => font_name(name),
        None => ("", None, None),
    };
    CharAttrs {
        font_family: t.font_family.as_ref().map(|_| family.into()),
        font_size: t.font_size.map(length),
        weight: t.font_weight.map(FontWeight::new),
        italic: t.italic,
        underline: t.underline.map(line_style),
        underline_color: t.underline_color.map(|c| match c {
            odf::LineColor::FontColor => LineColor::Text,
            odf::LineColor::Color(c) => LineColor::Custom(rgba(c)),
        }),
        strikethrough: t.line_through.map(line_style),
        strikethrough_color: t.line_through_color.map(|c| match c {
            odf::LineColor::FontColor => LineColor::Text,
            odf::LineColor::Color(c) => LineColor::Custom(rgba(c)),
        }),
        color: t.color.map(rgba),
        fill: text_fill(source, t),
        fill_page: t.fill_page,
        baseline: t.position.map(|p| match p {
            odf::TextPosition::Super => Baseline::Superscript,
            odf::TextPosition::Sub => Baseline::Subscript,
            odf::TextPosition::Percent(p) if p > 0.0 => Baseline::Superscript,
            odf::TextPosition::Percent(p) if p < 0.0 => Baseline::Subscript,
            odf::TextPosition::Percent(_) => Baseline::Normal,
        }),
        baseline_shift: None,
        capitalization,
        language,
        // The spacing of ODF is a length, the tracking of Pages a part of
        // the font size, which Desk keeps beside it.
        tracking: t.tracking.or_else(|| {
            t.letter_spacing
                .map(|l| (l.0 / size.max(1.0) * 1000.0).round() as i32)
        }),
        outline: outline(t),
        shadow: t.shadow.map(|s| shadow(s, t.shadow_opacity)),
        emphasis: t.emphasis.as_deref().map(emphasis),
        ligatures,
        font_features,
        background: t.background.map(background),
        field: None,
        link: None,
        bookmark: None,
        ruby: None,
        comments: None,
        change: None,
        formatted: None,
        former: None,
    }
}

/// The line around the letters: the one of `desk:text-outline`, or the
/// fine one of ODF.
pub(super) fn outline(t: &odf::TextProperties) -> Option<Option<TextOutline>> {
    let line = t.outline_line.as_deref().and_then(|line| {
        let mut words = line.split_whitespace();
        let width = words.next()?;
        Some(TextOutline {
            width: match width {
                "auto" => None,
                // As wide as the pane lets a line be.
                width => Some(length(odf::Length(
                    odf::Length::parse(width)?.0.clamp(0.1, 100.0),
                ))),
            },
            style: BorderStyle::from_name(words.next()?)?,
            color: match words.next()? {
                "text" => LineColor::Text,
                color => LineColor::Custom(rgba(odf::Color::parse(color)?)),
            },
            filled: words.next()? == "filled",
        })
    });
    line.map(Some)
        .or_else(|| t.outline.map(|on| on.then_some(TextOutline::HOLLOW)))
}

/// `desk:text-outline` of an outline, none for the fine one that ODF has.
fn odf_outline(outline: TextOutline) -> Option<String> {
    (outline != TextOutline::HOLLOW).then(|| {
        let width = outline
            .width
            .map_or("auto".to_owned(), |width| odf_length(width).to_string());
        let color = match outline.color {
            LineColor::Text => "text".to_owned(),
            LineColor::Custom(color) => odf_color(color).to_string(),
        };
        let fill = if outline.filled { "filled" } else { "hollow" };
        format!("{width} {} {color} {fill}", outline.style.name())
    })
}

/// The gradient or picture that fills the letters of ODF text
/// properties: none for `desk:text-fill="none"`, and nothing set when
/// there is no `desk:text-fill` or what it names is missing (PXV-04).
fn text_fill(source: &Source<'_>, t: &odf::TextProperties) -> Option<Option<Fill>> {
    match t.fill.as_deref()? {
        "none" => Some(None),
        "gradient" => {
            let name = t.fill_gradient_name.as_deref()?;
            let gradient = source.gradient(name)?;
            Some(Some(objects::model_gradient(gradient)))
        }
        "bitmap" => {
            let picture = objects::fill_picture(source, t.fill_image_name.as_deref()?)?;
            let mode = match t.fill_image_mode.as_deref() {
                Some("scale-to-fit") => ImageFill::ScaleToFit,
                Some("stretch") => ImageFill::Stretch,
                Some("original-size") => ImageFill::OriginalSize,
                Some("tile") => ImageFill::Tile(objects::percent_of_tile(t.fill_image_scale)),
                _ => ImageFill::ScaleToFill,
            };
            let tint = t.fill_tint.map(|color| Rgba {
                a: (t.fill_tint_opacity.unwrap_or(100.0).clamp(0.0, 100.0) * 2.55).round() as u8,
                ..rgba(color)
            });
            Some(Some(Fill::Image {
                picture,
                mode,
                tint,
            }))
        }
        _ => None,
    }
}

/// The name of a way to size a picture that fills, as
/// `desk:fill-image-mode` writes it.
fn image_mode_name(mode: ImageFill) -> &'static str {
    match mode {
        ImageFill::ScaleToFill => "scale-to-fill",
        ImageFill::ScaleToFit => "scale-to-fit",
        ImageFill::Stretch => "stretch",
        ImageFill::OriginalSize => "original-size",
        ImageFill::Tile(_) => "tile",
    }
}

/// What fills the pages of a master page (W098), from ODF: none when
/// what it names is missing.
pub(super) fn page_fill(source: &Source<'_>, fill: &odf::PageFill) -> Option<Fill> {
    match fill.fill.as_str() {
        "solid" => fill.color.map(|c| Fill::Color(rgba(c))),
        "gradient" => {
            let name = fill.gradient_name.as_deref()?;
            let gradient = source.gradient(name)?;
            Some(objects::model_gradient(gradient))
        }
        "bitmap" => {
            let picture = objects::fill_picture(source, fill.image_name.as_deref()?)?;
            let mode = match (fill.image_mode.as_deref(), fill.repeat.as_deref()) {
                (Some("scale-to-fill"), _) => ImageFill::ScaleToFill,
                (Some("scale-to-fit"), _) => ImageFill::ScaleToFit,
                (Some("original-size"), _) | (None, Some("no-repeat")) => ImageFill::OriginalSize,
                // Repeat is what ODF does when it names neither.
                (Some("tile"), _) | (None, Some("repeat") | None) => {
                    objects::tile(&picture, fill.image_width)
                }
                _ => ImageFill::Stretch,
            };
            let tint = fill.tint.map(|color| Rgba {
                a: (fill.tint_opacity.unwrap_or(100.0).clamp(0.0, 100.0) * 2.55).round() as u8,
                ..rgba(color)
            });
            Some(Fill::Image {
                picture,
                mode,
                tint,
            })
        }
        _ => None,
    }
}

/// The gradients and pictures that fill letters (PXV-04), which go to
/// `office:styles` beside those of the objects, under names of their own.
pub(super) struct TextFills {
    gradients: Gradients,
    images: Vec<odf::FillImage>,
    pictures: Vec<(String, Vec<u8>)>,
}

impl TextFills {
    pub(super) fn new() -> Self {
        Self {
            gradients: Gradients::new("Text_Gradient_", Vec::new()),
            images: Vec::new(),
            pictures: Vec::new(),
        }
    }

    /// The name of the fill image of a picture, added to the package when
    /// it is not there yet.
    pub(super) fn image(&mut self, picture: &desk_model::Picture) -> String {
        let href = match self.pictures.iter().find(|(_, b)| b == picture.data()) {
            Some((href, _)) => href.clone(),
            None => {
                let href = format!(
                    "Pictures/text-fill{}.{}",
                    self.pictures.len() + 1,
                    picture.format().extension()
                );
                self.pictures.push((href.clone(), picture.data().to_vec()));
                href
            }
        };
        if let Some(existing) = self.images.iter().find(|i| i.href == href) {
            return existing.name.clone();
        }
        let name = format!("Text_Image_{}", self.images.len() + 1);
        self.images.push(odf::FillImage {
            name: name.clone(),
            href,
        });
        name
    }

    /// Adds the gradients and pictures to a document and its pictures.
    pub(super) fn finish(self, out: &mut odf::TextDocument, pictures: &mut Vec<(String, Vec<u8>)>) {
        out.gradients.extend(self.gradients.into_gradients());
        out.fill_images.extend(self.images);
        pictures.extend(self.pictures);
    }

    /// What fills the pages of a section, in ODF (W098), with its
    /// gradient or picture added.
    pub(super) fn page_fill(&mut self, fill: &Fill) -> odf::PageFill {
        match fill {
            Fill::Color(color) => odf::PageFill {
                fill: "solid".into(),
                color: Some(odf_color(*color)),
                ..odf::PageFill::default()
            },
            &Fill::Gradient { from, to, angle } => odf::PageFill {
                fill: "gradient".into(),
                gradient_name: Some(self.gradients.name(objects::odf_gradient(from, to, angle))),
                ..odf::PageFill::default()
            },
            Fill::Advanced(gradient) => odf::PageFill {
                fill: "gradient".into(),
                gradient_name: Some(
                    self.gradients
                        .name(objects::odf_advanced_gradient(gradient)),
                ),
                ..odf::PageFill::default()
            },
            Fill::Image {
                picture,
                mode,
                tint,
            } => odf::PageFill {
                fill: "bitmap".into(),
                image_name: Some(self.image(picture)),
                repeat: Some(
                    match mode {
                        ImageFill::Tile(_) => "repeat",
                        ImageFill::OriginalSize => "no-repeat",
                        _ => "stretch",
                    }
                    .into(),
                ),
                image_mode: Some(image_mode_name(*mode).into()),
                image_width: objects::tile_size(picture, *mode).map(|(width, _)| width),
                image_height: objects::tile_size(picture, *mode).map(|(_, height)| height),
                tint: tint.map(odf_color),
                tint_opacity: tint.map(|t| (f64::from(t.a) / 2.55 * 10.0).round() / 10.0),
                ..odf::PageFill::default()
            },
            // Kinds of fill that pages do not have yet are no fill.
            #[allow(unreachable_patterns)]
            _ => odf::PageFill {
                fill: "none".into(),
                ..odf::PageFill::default()
            },
        }
    }

    /// The fill attributes of ODF text properties for a fill of letters.
    pub(super) fn properties(&mut self, fill: Option<&Fill>, t: &mut odf::TextProperties) {
        match fill {
            None => t.fill = Some("none".into()),
            Some(&Fill::Gradient { from, to, angle }) => {
                t.fill = Some("gradient".into());
                t.fill_gradient_name =
                    Some(self.gradients.name(objects::odf_gradient(from, to, angle)));
            }
            Some(Fill::Advanced(gradient)) => {
                t.fill = Some("gradient".into());
                t.fill_gradient_name = Some(
                    self.gradients
                        .name(objects::odf_advanced_gradient(gradient)),
                );
            }
            Some(Fill::Image {
                picture,
                mode,
                tint,
            }) => {
                t.fill = Some("bitmap".into());
                t.fill_image_name = Some(self.image(picture));
                t.fill_image_mode = Some(image_mode_name(*mode).into());
                if let ImageFill::Tile(percent) = *mode
                    && percent != 100
                {
                    t.fill_image_scale = Some(f64::from(percent));
                }
                if let Some(tint) = *tint {
                    t.fill_tint = Some(odf_color(tint));
                    t.fill_tint_opacity = Some((f64::from(tint.a) / 2.55 * 10.0).round() / 10.0);
                }
            }
            // A plain color is the color of the text.
            Some(_) => t.fill = Some("none".into()),
        }
    }
}

/// The ODF text properties of character attributes, at a level of styles,
/// a style or a run, whose format resolves to `resolved`, with the
/// gradients and pictures that fill letters added to `fills`.
pub(super) fn text_properties(
    a: &CharAttrs,
    resolved: &CharFormat,
    fills: &mut TextFills,
) -> odf::TextProperties {
    let (language, script, country) = match &a.language {
        Some(language) if language.tag() != "und" => {
            let mut parts = language.tag().split('-');
            let lang = parts.next().map(str::to_owned);
            let mut script = None;
            let mut country = None;
            for part in parts {
                if part.len() == 4 && script.is_none() && country.is_none() {
                    script = Some(part.to_owned());
                } else if country.is_none() {
                    country = Some(part.to_owned());
                }
            }
            (lang, script, country)
        }
        Some(_) => (Some("zxx".to_owned()), None, None),
        None => (None, None, None),
    };
    let line = |style: LineStyle| match style {
        LineStyle::None => odf::Line::None,
        LineStyle::Single => odf::Line::Single,
        LineStyle::Double => odf::Line::Double,
    };
    // Ligatures and features go with the font name, which they need.
    let font_family = if a.font_family.is_some()
        || a.ligatures.is_some()
        || a.font_features.as_ref().is_some_and(|f| !f.is_empty())
    {
        Some(odf_font_name(
            a.font_family.as_deref().unwrap_or(&resolved.font_family),
            a.ligatures,
            a.font_features.as_ref(),
        ))
    } else {
        None
    };
    let mut out = odf::TextProperties {
        font_family,
        font_size: a.font_size.map(odf_length),
        font_size_percent: None,
        font_weight: a.weight.map(FontWeight::value),
        italic: a.italic,
        underline: a.underline.map(line),
        underline_color: a.underline_color.map(|c| match c {
            LineColor::Text => odf::LineColor::FontColor,
            LineColor::Custom(c) => odf::LineColor::Color(odf_color(c)),
        }),
        line_through: a.strikethrough.map(line),
        line_through_color: a.strikethrough_color.map(|c| match c {
            LineColor::Text => odf::LineColor::FontColor,
            LineColor::Custom(c) => odf::LineColor::Color(odf_color(c)),
        }),
        color: a.color.map(odf_color),
        position: a.baseline.map(|b| match b {
            Baseline::Normal => odf::TextPosition::Percent(0.0),
            Baseline::Superscript => odf::TextPosition::Super,
            Baseline::Subscript => odf::TextPosition::Sub,
        }),
        position_scale: a.baseline.map(|b| match b {
            Baseline::Normal => 100.0,
            Baseline::Superscript | Baseline::Subscript => SCRIPT_SCALE,
        }),
        transform: a.capitalization.map(|c| match c {
            Capitalization::AllCaps => odf::TextTransform::Uppercase,
            Capitalization::Title | Capitalization::Start => odf::TextTransform::Capitalize,
            Capitalization::None | Capitalization::SmallCaps => odf::TextTransform::None,
        }),
        title_case: a.capitalization.and_then(|c| match c {
            Capitalization::Title => Some(true),
            Capitalization::Start => Some(false),
            _ => None,
        }),
        small_caps: a.capitalization.map(|c| c == Capitalization::SmallCaps),
        language,
        country,
        script,
        letter_spacing: a
            .tracking
            .map(|t| odf::Length(f64::from(t) / 1000.0 * resolved.font_size.to_pt())),
        tracking: a.tracking,
        outline: a
            .outline
            .map(|outline| outline.is_some_and(|line| !line.filled)),
        outline_line: a.outline.flatten().and_then(odf_outline),
        shadow: a.shadow.map(odf_shadow),
        emphasis: a.emphasis.map(odf_emphasis),
        shadow_opacity: a
            .shadow
            .flatten()
            .filter(|s| s.opacity < 100)
            .map(|s| f64::from(s.opacity)),
        background: a.background.map(odf_background),
        fill_page: a.fill_page,
        // A paragraph attribute, which the paragraph styles write.
        hyphenate: None,
        desk_hyphenate: None,
        ..odf::TextProperties::default()
    };
    if let Some(fill) = &a.fill {
        fills.properties(fill.as_ref(), &mut out);
    }
    out
}

pub(super) fn para_attrs(p: &odf::ParagraphProperties, t: &odf::TextProperties) -> ParaAttrs {
    let line_spacing = if let Some(at_least) = p.line_height_at_least {
        Some(LineSpacing::AtLeast(length(at_least)))
    } else if let Some(between) = p.line_spacing {
        Some(LineSpacing::Between(length(between)))
    } else {
        p.line_height.map(|h| match h {
            odf::LineHeight::Normal => LineSpacing::SINGLE,
            odf::LineHeight::Percent(percent) => LineSpacing::Multiple {
                percent: percent.round().clamp(1.0, 10_000.0) as u32,
            },
            odf::LineHeight::Exactly(l) => LineSpacing::Exactly(length(l)),
        })
    };
    let widow_control = match (p.widows, p.orphans) {
        (None, None) => None,
        (widows, orphans) => Some(widows.unwrap_or(0) >= 2 || orphans.unwrap_or(0) >= 2),
    };
    // The direction of the paragraph (W071); the vertical modes belong to
    // the page, not to a paragraph of Desk.
    let direction = p.writing_mode.and_then(|mode| match mode {
        odf::WritingMode::LrTb => Some(Direction::LeftToRight),
        odf::WritingMode::RlTb => Some(Direction::RightToLeft),
        _ => None,
    });
    // From right to left, LibreOffice reads `fo:margin-left` as the indent
    // at the start of the line, on the right, and `fo:text-align` start
    // and end as left and right whatever the direction; Desk reads them as
    // LibreOffice writes them (W071).
    let rtl = direction.is_some_and(Direction::is_rtl);
    let (margin_left, margin_right) = if rtl {
        (p.margin_right, p.margin_left)
    } else {
        (p.margin_left, p.margin_right)
    };
    ParaAttrs {
        hyphenate: t.desk_hyphenate.or(t.hyphenate),
        alignment: p.align.map(|a| match a {
            _ if p.align_auto => Alignment::Auto,
            odf::TextAlign::Start | odf::TextAlign::Left => Alignment::Left,
            odf::TextAlign::Center => Alignment::Center,
            odf::TextAlign::End | odf::TextAlign::Right => Alignment::Right,
            odf::TextAlign::Justify => Alignment::Justify,
        }),
        direction,
        line_spacing,
        space_before: p.margin_top.map(length),
        space_after: p.margin_bottom.map(length),
        first_line_indent: p.text_indent.map(length),
        left_indent: margin_left.map(length),
        right_indent: margin_right.map(length),
        page_break_before: p.break_before.and_then(|b| match b {
            odf::Break::Page => Some(true),
            odf::Break::Column => None,
            _ => Some(false),
        }),
        column_break_before: p
            .break_before
            .and_then(|b| (b == odf::Break::Column).then_some(true)),
        // Sections and layouts come from the section elements.
        start: None,
        keep_with_next: p.keep_with_next,
        keep_lines_together: p.keep_together,
        widow_control,
        tab_stops: p
            .tab_stops
            .as_ref()
            .map(|stops| TabStops::new(stops.iter().map(tab_stop))),
        default_tab_interval: p
            .tab_stop_distance
            .map(length)
            .filter(|l| l.millipoints() > 0),
        background: p.background.map(background),
        border: para_border(p),
        // One line or none is no drop cap, which takes away that of the
        // style (PXV-06). The first word counts as its first character.
        drop_cap: p.drop_cap.as_ref().map(|d| {
            (d.lines >= 2).then(|| DropCap {
                lines: d.lines.min(u32::from(u8::MAX)) as u8,
                characters: d.length.clamp(1, u32::from(u8::MAX)) as u8,
                distance: d.distance.map_or(Length::ZERO, length),
                raised: d
                    .raised
                    .unwrap_or(0)
                    .min(d.lines - 1)
                    .min(u32::from(u8::MAX)) as u8,
                // Other programs wrap the lines by the rectangle.
                follow_shape: d.follow_shape.unwrap_or(false),
                outdent: d.outdent.unwrap_or(0).min(200) as u8,
                background: d.background.as_ref().map(|b| {
                    let start = DropCapShape::default();
                    let percent = |v: Option<u32>, or: u8| v.map_or(or, |v| v.min(100) as u8);
                    DropCapShape {
                        fill: rgba(b.fill),
                        border_width: b.border_width.map_or(Length::ZERO, length),
                        border_color: b.border_color.map_or(start.border_color, rgba),
                        border_style: b
                            .border_style
                            .as_deref()
                            .and_then(BorderStyle::from_name)
                            .unwrap_or(start.border_style),
                        scale: percent(b.scale, start.scale).max(10),
                        radius: percent(b.radius, start.radius),
                    }
                }),
            })
        }),
        // Lists come from the list elements and list styles.
        list_style: None,
        list_level: None,
        list_start: None,
        list_override: None,
        list_header: None,
        toc_entry: None,
        break_change: None,
        break_former: None,
        format_change: None,
        formatted: None,
    }
}

/// The lines of a paragraph from its ODF borders, all as the first that
/// it has.
fn para_border(p: &odf::ParagraphProperties) -> Option<ParaBorder> {
    let sides = [
        (p.border_top, p.padding_top),
        (p.border_bottom, p.padding_bottom),
        (p.border_left, p.padding_left),
        (p.border_right, p.padding_right),
    ];
    if sides.iter().all(|(border, _)| border.is_none()) {
        return None;
    }
    let is_line = |border: Option<odf::Border>| matches!(border, Some(odf::Border::Line { .. }));
    let first = sides.iter().find_map(|(border, padding)| match border {
        Some(odf::Border::Line {
            width,
            style,
            color,
        }) => Some((*width, *style, *color, *padding)),
        _ => None,
    });
    let Some((width, style, color, padding)) = first else {
        return Some(ParaBorder::default());
    };
    let [above, below, left, right] = sides.map(|(border, _)| is_line(border));
    Some(ParaBorder {
        sides: BorderSides {
            above,
            below,
            left,
            right,
        },
        width: length(width),
        color: rgba(color),
        style: border_style(style),
        offset: padding.map_or(Length::ZERO, length),
        rounded: p.border_rounded.unwrap_or(false),
    })
}

fn border_style(style: odf::BorderLine) -> BorderStyle {
    match style {
        odf::BorderLine::Solid => BorderStyle::Solid,
        odf::BorderLine::Dashed => BorderStyle::Dashed,
        odf::BorderLine::Dotted => BorderStyle::Dotted,
    }
}

/// The line of `fo:border` for a style, solid for an artistic line,
/// which ODF has not.
fn odf_border_style(style: BorderStyle) -> odf::BorderLine {
    match style {
        BorderStyle::Solid | BorderStyle::Artistic(_) => odf::BorderLine::Solid,
        BorderStyle::Dashed | BorderStyle::LongDashed => odf::BorderLine::Dashed,
        BorderStyle::Dotted | BorderStyle::RoundDots => odf::BorderLine::Dotted,
    }
}

/// Writes the rules or border of a paragraph as ODF borders, with
/// `none` on the sides without a line.
pub(super) fn odf_border(p: &mut odf::ParagraphProperties, border: &ParaBorder) {
    let line = odf::Border::Line {
        width: odf_length(border.width),
        style: odf_border_style(border.style),
        color: odf_color(border.color),
    };
    let sides = border.sides;
    let side = |on: bool| {
        if on {
            (Some(line), Some(odf_length(border.offset)))
        } else {
            (Some(odf::Border::None), None)
        }
    };
    (p.border_top, p.padding_top) = side(sides.above);
    (p.border_bottom, p.padding_bottom) = side(sides.below);
    (p.border_left, p.padding_left) = side(sides.left);
    (p.border_right, p.padding_right) = side(sides.right);
    p.border_rounded = border.rounded.then_some(true);
}

fn tab_stop(stop: &odf::TabStop) -> TabStop {
    let leader = match stop.leader_text {
        Some('.' | '\u{2026}') => TabLeader::Dots,
        Some('-' | '\u{2013}' | '\u{2014}') => TabLeader::Dashes,
        Some('_') => TabLeader::Line,
        Some('\u{2192}') => TabLeader::Arrows,
        _ => match stop.leader_style {
            odf::LeaderStyle::None => TabLeader::None,
            odf::LeaderStyle::Solid => TabLeader::Line,
            odf::LeaderStyle::Dotted => TabLeader::Dots,
            odf::LeaderStyle::Dash => TabLeader::Dashes,
        },
    };
    TabStop {
        position: length(stop.position),
        alignment: match stop.kind {
            odf::TabType::Left => TabAlignment::Left,
            odf::TabType::Center => TabAlignment::Center,
            odf::TabType::Right => TabAlignment::Right,
            odf::TabType::Char => TabAlignment::Decimal,
        },
        leader,
        decimal: stop.char.unwrap_or('.'),
    }
}

pub(super) fn odf_tab_stop(stop: &TabStop) -> odf::TabStop {
    let (leader_style, leader_text) = match stop.leader {
        TabLeader::None => (odf::LeaderStyle::None, None),
        TabLeader::Dots => (odf::LeaderStyle::Dotted, Some('.')),
        TabLeader::Dashes => (odf::LeaderStyle::Dash, Some('-')),
        TabLeader::Line => (odf::LeaderStyle::Solid, Some('_')),
        TabLeader::Arrows => (odf::LeaderStyle::Solid, Some('\u{2192}')),
    };
    odf::TabStop {
        position: odf_length(stop.position),
        kind: match stop.alignment {
            TabAlignment::Left => odf::TabType::Left,
            TabAlignment::Center => odf::TabType::Center,
            TabAlignment::Right => odf::TabType::Right,
            TabAlignment::Decimal => odf::TabType::Char,
        },
        char: (stop.alignment == TabAlignment::Decimal).then_some(stop.decimal),
        leader_style,
        leader_text,
    }
}

/// The tab stops moved by a distance, as between the left edge of the
/// text, where the model measures them from, and the indent, where ODF
/// does.
pub(super) fn shifted(stops: &TabStops, by: Length) -> TabStops {
    TabStops::new(stops.stops().iter().map(|s| TabStop {
        position: s.position + by,
        ..*s
    }))
}

/// Whether a level of styles, a style or a paragraph, must say where its
/// tab stops are, because the indent they are measured from in ODF
/// changes there.
pub(super) fn tabs_move_at(attrs: &ParaAttrs, resolved: &ParaFormat) -> bool {
    (attrs.tab_stops.is_some() || attrs.left_indent.is_some()) && !resolved.tab_stops.is_empty()
}

/// `rtl` is whether the paragraph or the style runs from right to left,
/// with what it inherits: its start is then on the right (W071).
///
/// From right to left, the alignment is left or right, which every program
/// reads alike, and the margins are swapped, as LibreOffice reads
/// `fo:margin-left` as the indent at the start of the line (W071).
pub(super) fn paragraph_properties(a: &ParaAttrs, rtl: bool) -> odf::ParagraphProperties {
    let (margin_left, margin_right) = if rtl {
        (a.right_indent, a.left_indent)
    } else {
        (a.left_indent, a.right_indent)
    };
    let mut p = odf::ParagraphProperties {
        align: a.alignment.map(|align| match align {
            Alignment::Left if rtl => odf::TextAlign::Left,
            Alignment::Right | Alignment::Auto if rtl => odf::TextAlign::Right,
            Alignment::Left | Alignment::Auto => odf::TextAlign::Start,
            Alignment::Center => odf::TextAlign::Center,
            Alignment::Right => odf::TextAlign::End,
            Alignment::Justify => odf::TextAlign::Justify,
        }),
        align_auto: a.alignment == Some(Alignment::Auto),
        writing_mode: a.direction.map(|d| match d {
            Direction::LeftToRight => odf::WritingMode::LrTb,
            Direction::RightToLeft => odf::WritingMode::RlTb,
        }),
        margin_top: a.space_before.map(odf_length),
        margin_bottom: a.space_after.map(odf_length),
        margin_left: margin_left.map(odf_length),
        margin_right: margin_right.map(odf_length),
        text_indent: a.first_line_indent.map(odf_length),
        break_before: match (a.page_break_before, a.column_break_before) {
            (Some(true), _) => Some(odf::Break::Page),
            (_, Some(true)) => Some(odf::Break::Column),
            (Some(false), _) | (_, Some(false)) => Some(odf::Break::Auto),
            (None, None) => None,
        },
        keep_with_next: a.keep_with_next,
        keep_together: a.keep_lines_together,
        widows: a.widow_control.map(|w| if w { 2 } else { 0 }),
        orphans: a.widow_control.map(|w| if w { 2 } else { 0 }),
        tab_stops: a
            .tab_stops
            .as_ref()
            .map(|stops| stops.stops().iter().map(odf_tab_stop).collect()),
        tab_stop_distance: a.default_tab_interval.map(odf_length),
        background: a.background.map(odf_background),
        drop_cap: a.drop_cap.map(|cap| match cap {
            Some(cap) => odf::DropCap {
                length: u32::from(cap.characters),
                lines: u32::from(cap.lines),
                distance: Some(odf_length(cap.distance)),
                raised: (cap.raised > 0).then_some(u32::from(cap.raised)),
                follow_shape: Some(cap.follow_shape),
                outdent: (cap.outdent > 0).then_some(u32::from(cap.outdent)),
                background: cap.background.map(|b| odf::DropCapBackground {
                    fill: odf_color(b.fill),
                    border_width: (b.border_width > Length::ZERO)
                        .then(|| odf_length(b.border_width)),
                    border_color: (b.border_width > Length::ZERO)
                        .then(|| odf_color(b.border_color)),
                    border_style: (b.border_width > Length::ZERO
                        && b.border_style != BorderStyle::Solid)
                        .then(|| b.border_style.name().to_owned()),
                    scale: Some(u32::from(b.scale)),
                    radius: Some(u32::from(b.radius)),
                }),
            },
            None => odf::DropCap {
                length: 1,
                lines: 1,
                ..odf::DropCap::default()
            },
        }),
        ..odf::ParagraphProperties::default()
    };
    if let Some(border) = &a.border {
        odf_border(&mut p, border);
    }
    // A section starts a page, numbered from its first number or on from
    // the page before, for other programs.
    if let Some(Some(start)) = &a.start
        && let Start::Section(section, _) = &**start
    {
        p.break_before = Some(odf::Break::Page);
        p.page_number = Some(section.first_number);
    }
    match a.line_spacing {
        Some(LineSpacing::Multiple { percent }) => {
            p.line_height = Some(odf::LineHeight::Percent(f64::from(percent)));
        }
        Some(LineSpacing::Exactly(l)) => {
            p.line_height = Some(odf::LineHeight::Exactly(odf_length(l)))
        }
        Some(LineSpacing::AtLeast(l)) => p.line_height_at_least = Some(odf_length(l)),
        Some(LineSpacing::Between(l)) => p.line_spacing = Some(odf_length(l)),
        None => {}
    }
    p
}

/// A style of drop caps from its line in the settings: words of a name,
/// `=` and a value, as `lines=3 weight=700 color=#000000`, which
/// [`odf_drop_cap_style`] writes.
pub(super) fn drop_cap_style(line: &str) -> Option<DropCapStyle> {
    let mut style = DropCapStyle::library()[0];
    let mut shape: Option<DropCapShape> = None;
    let number = |v: &str, max: u32| {
        v.trim_end_matches('%')
            .parse::<u32>()
            .ok()
            .map(|n| n.min(max))
    };
    for word in line.split_whitespace() {
        let (name, value) = word.split_once('=')?;
        let cap = &mut style.cap;
        match name {
            "lines" => cap.lines = number(value, 255)?.max(2) as u8,
            "characters" => cap.characters = number(value, 255)?.max(1) as u8,
            "raised" => cap.raised = number(value, 255)? as u8,
            "wrap" => cap.follow_shape = value == "shape",
            "distance" => cap.distance = length(odf::Length::parse(value)?),
            "outdent" => cap.outdent = number(value, 200)? as u8,
            "weight" => style.weight = desk_model::FontWeight::new(number(value, 900)? as u16),
            "color" => style.color = rgba(odf::Color::parse(value)?),
            "fill" => {
                shape.get_or_insert_with(DropCapShape::default).fill =
                    rgba(odf::Color::parse(value)?)
            }
            "border" => {
                shape.get_or_insert_with(DropCapShape::default).border_width =
                    length(odf::Length::parse(value)?)
            }
            "border-color" => {
                shape.get_or_insert_with(DropCapShape::default).border_color =
                    rgba(odf::Color::parse(value)?)
            }
            "border-style" => {
                shape.get_or_insert_with(DropCapShape::default).border_style =
                    BorderStyle::from_name(value).unwrap_or_default()
            }
            "scale" => {
                shape.get_or_insert_with(DropCapShape::default).scale =
                    number(value, 100)?.max(10) as u8
            }
            "radius" => {
                shape.get_or_insert_with(DropCapShape::default).radius = number(value, 100)? as u8
            }
            _ => {}
        }
    }
    style.cap.raised = style.cap.raised.min(style.cap.lines - 1);
    style.cap.background = shape;
    Some(style)
}

pub(super) fn odf_drop_cap_style(style: &DropCapStyle) -> String {
    let cap = &style.cap;
    let mut line = format!(
        "lines={} characters={} raised={} wrap={} distance={} outdent={}% weight={} color={}",
        cap.lines,
        cap.characters,
        cap.raised,
        if cap.follow_shape {
            "shape"
        } else {
            "rectangle"
        },
        odf_length(cap.distance),
        cap.outdent,
        style.weight.value(),
        odf_color(style.color),
    );
    if let Some(shape) = cap.background {
        let border_style = shape.border_style.name();
        line.push_str(&format!(
            " fill={} border={} border-color={} border-style={border_style} scale={}% radius={}%",
            odf_color(shape.fill),
            odf_length(shape.border_width),
            odf_color(shape.border_color),
            shape.scale,
            shape.radius,
        ));
    }
    line
}

/// An emphasis mark from `style:text-emphasize` (W071): a shape and
/// `above` or `below`, or `none`.
fn emphasis(value: &str) -> desk_model::Emphasis {
    use desk_model::EmphasisMark;
    let mut words = value.split_whitespace();
    let mark = match words.next() {
        Some("dot") => EmphasisMark::Dot,
        Some("circle") => EmphasisMark::Circle,
        Some("disc") => EmphasisMark::Disc,
        Some("accent") => EmphasisMark::Accent,
        _ => EmphasisMark::None,
    };
    desk_model::Emphasis {
        mark,
        below: words.next() == Some("below"),
    }
}

/// `style:text-emphasize` of an emphasis mark (W071).
fn odf_emphasis(emphasis: desk_model::Emphasis) -> String {
    use desk_model::EmphasisMark;
    let mark = match emphasis.mark {
        EmphasisMark::None => return "none".to_owned(),
        EmphasisMark::Dot => "dot",
        EmphasisMark::Circle => "circle",
        EmphasisMark::Disc => "disc",
        EmphasisMark::Accent => "accent",
    };
    format!("{mark} {}", if emphasis.below { "below" } else { "above" })
}

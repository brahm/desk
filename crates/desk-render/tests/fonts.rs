// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Fonts whose one file holds every weight, as Adwaita Sans does, drawn at
//! the weight of the text (W050, FMT-01, B-359).

use std::sync::Arc;

use desk_layout::paginate_texts;
use desk_model::{
    CharFormat, FontWeight, Length, Metadata, PageSetup, ParaFormat, TabLeader, TabStop, TabStops,
};
use desk_render::{DisplayList, Item, Painter, cairo};
use desk_text::{ParagraphText, TextSystem};

/// A page with texts of these weights, in a line at 100 points in the test
/// font, whose letters are rectangles: 10 points wide at the weight 400, and
/// 28 at 700.
fn page(paragraph: ParaFormat, texts: &[(&str, u16)]) -> DisplayList {
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/fixtures/fonts/DeskVariable.ttf"
    );
    let mut system = TextSystem::new();
    assert_eq!(system.add_fonts(std::fs::read(font).unwrap()), 1);
    let format = |weight| CharFormat {
        font_family: Arc::from("Desk Variable"),
        font_size: Length::from_points(100),
        weight: FontWeight::new(weight),
        ..CharFormat::default()
    };
    let runs = texts.iter().map(|(text, weight)| (*text, format(*weight)));
    let text = ParagraphText::from_runs(paragraph, format(400), runs);
    let layout = paginate_texts(PageSetup::default(), &[text], &mut system);
    DisplayList::pages(&layout).remove(0)
}

/// How many points of the page are dark, on the darkest row of what is
/// painted at one pixel a point.
fn widest(paint: impl FnOnce(&cairo::Context)) -> usize {
    let size = 850;
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).unwrap();
    paint(&cairo::Context::new(&surface).unwrap());
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap();
    data.chunks(stride)
        .map(|row| row.chunks(4).filter(|pixel| pixel[3] > 127).count())
        .max()
        .unwrap()
}

#[test]
fn b359_w050_the_weight_of_a_variable_font_shows_on_the_page_and_in_a_pdf() {
    let texts: [(&[(&str, u16)], usize); 4] = [
        (&[("H", 400)], 10),
        (&[("H", 700)], 28),
        (&[("H", 900)], 40),
        // Two weights of one file on the same page.
        (&[("H", 400), ("H", 700), ("H", 400)], 48),
    ];
    for (texts, wide) in texts {
        let list = page(ParaFormat::default(), texts);
        let mut painter = Painter::new().unwrap();
        let seen = widest(|cr| painter.paint(cr, &list).unwrap());
        assert!(seen.abs_diff(wide) <= 1, "{texts:?}: {seen}");
        let pdf = painter.pdf_bytes(&[list], &Metadata::default()).unwrap();
        let bytes = cairo::glib::Bytes::from_owned(pdf);
        let pdf = poppler::Document::from_bytes(&bytes, None).unwrap();
        let first = pdf.page(0).unwrap();
        let seen = widest(|cr| first.render(cr));
        assert!(seen.abs_diff(wide) <= 1, "{texts:?} in the PDF: {seen}");
        assert_eq!(first.text().unwrap().trim(), "H".repeat(texts.len()));
    }
}

#[test]
fn b359_the_dots_of_a_leader_are_apart_as_the_weight_draws_them() {
    let tab = ParaFormat {
        tab_stops: TabStops::new([TabStop {
            leader: TabLeader::Dots,
            ..TabStop::left(Length::from_points(300))
        }]),
        ..ParaFormat::default()
    };
    let steps = |weight| -> Vec<f32> {
        let list = page(tab.clone(), &[("\tH", weight)]);
        let dots = list.items.iter().find_map(|item| match item {
            Item::Glyphs { glyphs, text, .. } if text.starts_with('.') => Some(glyphs.clone()),
            _ => None,
        });
        dots.unwrap()
            .windows(2)
            .map(|two| two[1].x - two[0].x)
            .collect()
    };
    assert!(steps(400).iter().all(|step| (step - 30.0).abs() < 0.01));
    assert!(steps(700).iter().all(|step| (step - 48.0).abs() < 0.01));
}

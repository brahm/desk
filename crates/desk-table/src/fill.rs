// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What fills a cell or an object: a color, a gradient or a picture (TAB-22,
//! OBJ-09).

use serde::{Deserialize, Deserializer, Serialize};

use crate::cell::Rgba;
use crate::picture::Picture;

/// What fills an object.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fill {
    /// One color.
    Color(Rgba),
    /// A color that turns into another along a straight line across the
    /// object (OBJ-09).
    Gradient {
        /// The color where it starts.
        #[serde(rename = "start")]
        from: Rgba,
        /// The color where it ends.
        #[serde(rename = "end")]
        to: Rgba,
        /// Which way it goes, in hundredths of a degree counterclockwise
        /// from left to right, as Pages measures it: 9000 goes from the
        /// bottom up. A file has it in degrees.
        #[serde(with = "degrees")]
        angle: i32,
    },
    /// Colors that turn into each other one after another, along a line
    /// or out from a point: the advanced gradient of Pages (OBJ-41).
    Advanced(Gradient),
    /// A picture, sized to the object as the mode says (OBJ-09).
    Image {
        /// The picture. The table of a file does not have its data, which
        /// is a part of the file of its own.
        #[serde(skip, default = "Picture::unread")]
        picture: Picture,
        /// How it is sized to the object.
        mode: ImageFill,
        /// A color laid over it, with its opacity in its alpha: the
        /// tinted image fill of Pages (OBJ-42).
        tint: Option<Rgba>,
    },
}

impl Fill {
    /// Nothing, in the place of what a cell would have else.
    pub const NOTHING: Self = Self::Color(Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    });

    /// The color for a program that fills with one color only: the first of
    /// a gradient, and none for a picture.
    pub fn one_color(&self) -> Option<Rgba> {
        match self {
            Self::Color(color) => Some(*color),
            Self::Gradient { from, .. } => Some(*from),
            Self::Advanced(gradient) => {
                let first = gradient.stops.iter().min_by_key(|stop| stop.at);
                first.map(|stop| stop.color)
            }
            Self::Image { .. } => None,
        }
    }
}

/// An angle in hundredths of a degree, in degrees in a file.
mod degrees {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(angle: &i32, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_f64(f64::from(*angle) / 100.0)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<i32, D::Error> {
        let degrees = f64::deserialize(from)?;
        Ok((degrees * 100.0).round() as i32)
    }
}

/// The advanced gradient of Pages: several colors, with where each
/// one blends into the next, along a line or out from a point (OBJ-41).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Gradient {
    /// The colors, in order from where it starts; two at least.
    #[serde(deserialize_with = "two_stops")]
    pub stops: Vec<GradientStop>,
    /// Which way a gradient along a line goes, as in [`Fill::Gradient`].
    pub angle: i32,
    /// The point a radial gradient goes out from, in thousandths of the
    /// width and the height of the object from its top left corner; none
    /// along a line. It reaches the farthest corner.
    pub center: Option<(u16, u16)>,
}

/// The colors of a gradient of a file, which a damaged one can have too few of.
fn two_stops<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<GradientStop>, D::Error> {
    let stops = Vec::<GradientStop>::deserialize(from)?;
    match stops.len() >= 2 && stops.iter().all(|stop| stop.at <= 1000) {
        true => Ok(stops),
        false => Err(serde::de::Error::custom(
            "a gradient has two colors at least",
        )),
    }
}

/// A color of an advanced gradient.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GradientStop {
    /// Where it is, in thousandths of the way.
    pub at: u16,
    /// The color.
    pub color: Rgba,
    /// Where it is half blended into the next color, in thousandths of
    /// the way to it: 500 is halfway.
    pub blend: u16,
}

impl GradientStop {
    /// A color at a place, which blends halfway into the next.
    pub fn new(at: u16, color: Rgba) -> Self {
        Self {
            at: at.min(1000),
            color,
            blend: 500,
        }
    }
}

impl Gradient {
    /// The most colors of one, as each object that it fills has its own copy.
    pub const MAX_STOPS: usize = 100;

    /// A gradient along a line of the colors of a two color one.
    pub fn linear(from: Rgba, to: Rgba, angle: i32) -> Self {
        Self {
            stops: vec![GradientStop::new(0, from), GradientStop::new(1000, to)],
            angle,
            center: None,
        }
    }

    /// The colors to draw, by where they are from 0 to 1, with one more
    /// halfway between two where the blend is not in the middle.
    pub fn color_stops(&self) -> Vec<(f64, Rgba)> {
        let mut stops = self.stops.clone();
        stops.sort_by_key(|s| s.at);
        let mut out = Vec::new();
        for (i, stop) in stops.iter().enumerate() {
            out.push((f64::from(stop.at.min(1000)) / 1000.0, stop.color));
            if let Some(next) = stops.get(i + 1)
                && stop.blend != 500
                && next.at > stop.at
            {
                let at = f64::from(stop.at)
                    + f64::from(next.at - stop.at) * f64::from(stop.blend.clamp(1, 999)) / 1000.0;
                out.push((at.min(1000.0) / 1000.0, stop.color.mix(next.color)));
            }
        }
        out
    }
}

/// How a picture fills an object, as the Graphic inspector of Pages
/// offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageFill {
    /// As large as the object, on the side that leaves none of it empty,
    /// and cut on the other.
    #[default]
    ScaleToFill,
    /// As large as the object, on the side that shows all of the picture.
    ScaleToFit,
    /// To the size of the object, out of its proportions.
    Stretch,
    /// At its own size, in the middle of the object.
    OriginalSize,
    /// Over and over from the top left corner, at this percent of its own
    /// size.
    Tile(u16),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Table;

    #[test]
    fn obj_41_a_blend_point_off_the_middle_adds_the_color_halfway_there() {
        let gradient = Gradient {
            stops: vec![
                GradientStop {
                    blend: 250,
                    ..GradientStop::new(0, Rgba::BLACK)
                },
                GradientStop::new(1000, Rgba::WHITE),
            ],
            angle: 0,
            center: None,
        };
        assert_eq!(
            gradient.color_stops(),
            vec![
                (0.0, Rgba::BLACK),
                (0.25, Rgba::rgb(128, 128, 128)),
                (1.0, Rgba::WHITE)
            ]
        );
        assert_eq!(
            Gradient::linear(Rgba::BLACK, Rgba::WHITE, 0).color_stops(),
            vec![(0.0, Rgba::BLACK), (1.0, Rgba::WHITE)]
        );
    }

    /// TAB-22 (B-122-look-of-tables AC-21, NS-0393): a cell has a fill of its
    /// own, or none, in the place of that of the look of its table.
    #[test]
    fn b122_ac21_a_cell_has_a_fill_of_its_own_or_none() {
        let blue = Fill::Color(Rgba::rgb(0, 0, 255));
        let mut table = Table::<String>::new(4, 3);
        table.style.header_row_fill = Some(Rgba::BLACK);
        table.style.body_fill = None;
        table.style.alternating = Some(Rgba::WHITE);
        let black = Some(Fill::Color(Rgba::BLACK));
        assert_eq!(table.cell_fill(0, 1), black);
        // No fill over that of the table, and that of the table again.
        table.set_cell_fill(0, 1, None);
        assert_eq!(table.cell_fill(0, 1), None);
        assert_eq!(table.background(0, 1), None);
        table.set_cell_fill(0, 1, black.clone());
        assert_eq!(table.cell(0, 1).style.fill, None);
        // None where the table has none is no fill of its own.
        table.set_cell_fill(1, 1, None);
        assert_eq!(table.cell(1, 1).style.fill, None);
        // The fill of a cell stays over the color of every other row.
        assert_eq!(table.cell_fill(2, 1), Some(Fill::Color(Rgba::WHITE)));
        table.set_cell_fill(2, 1, Some(blue.clone()));
        assert_eq!(table.cell_fill(2, 1), Some(blue));
    }

    /// TAB-22 (B-122-look-of-tables AC-23): the fills stay in the table of a
    /// file, but for the data of a picture, which is a part of the file.
    #[test]
    fn b122_ac23_the_fills_of_cells_stay_in_a_file() {
        let gradient = Gradient {
            center: Some((250, 750)),
            ..Gradient::linear(Rgba::BLACK, Rgba::WHITE, 4500)
        };
        let two = Fill::Gradient {
            from: Rgba::BLACK,
            to: Rgba::WHITE,
            angle: 27_050,
        };
        let picture = Picture::from_svg(&b"<svg/>"[..], 3.0, 2.0).unwrap();
        let image = Fill::Image {
            picture: picture.clone(),
            mode: ImageFill::Tile(50),
            tint: Some(Rgba::BLACK),
        };
        let mut table = Table::<String>::new(2, 4);
        let fills = [Fill::Advanced(gradient), two, Fill::NOTHING, image];
        for (col, fill) in (0..).zip(&fills) {
            table.cell_mut(1, col).style.fill = Some(fill.clone());
        }
        let text = serde_json::to_string(&table).unwrap();
        // The angle is in degrees.
        assert!(text.contains("\"angle\":270.5"));
        let mut back: Table<String> = serde_json::from_str(&text).unwrap();
        if let Some(Fill::Image { picture: read, .. }) = &mut back.cell_mut(1, 3).style.fill {
            assert_ne!(*read, picture);
            *read = picture;
        }
        assert_eq!(back, table);
        // A gradient of a file of an older Desk.
        let old = r#"{"Gradient":{"start":{"r":0,"g":0,"b":0,"a":255},"end":{"r":255,"g":255,"b":255,"a":255},"angle":90}}"#;
        let old: Fill = serde_json::from_str(old).unwrap();
        let angle = 9000;
        assert_eq!(
            old,
            Fill::Gradient {
                from: Rgba::BLACK,
                to: Rgba::WHITE,
                angle
            }
        );
        // One color alone is no gradient.
        let one = r#"{"Advanced":{"stops":[],"angle":0,"center":null}}"#;
        assert!(serde_json::from_str::<Fill>(one).is_err());
    }
}

//! The formulas of Read mode.

mod cache;
#[cfg(feature = "math")]
mod engine;
#[cfg(not(feature = "math"))]
#[path = "math/no_engine.rs"]
mod engine;
mod texts;

use nagira_render::Item;
use rune::Color;
use rune::color::srgb_encode;

#[cfg(all(test, feature = "math"))]
pub(crate) use cache::LET_GO_AFTER;
pub(crate) use cache::{Around, Drawn, Formulas, Key, OwnPlaces, Shown};
#[cfg(all(test, feature = "math"))]
pub(crate) use engine::has_letters;
pub(crate) use texts::TextAt;

/// The clear margin around a formula in its picture, in em. Some letters reach beyond the room they take.
pub(crate) const MARGIN: f32 = 0.1;

/// What a formula is drawn for. Both are kept as whole numbers, so that a look can be compared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Look {
    /// Pixels for one em, as the bits of an `f32`.
    em: u32,
    /// In sRGB.
    ink: [u8; 3],
}

impl Look {
    /// `em` is in pixels.
    pub(crate) fn new(em: f32, ink: Color) -> Self {
        let encode = |channel: f32| (srgb_encode(channel).clamp(0.0, 1.0) * 255.0).round() as u8;
        Self {
            em: em.to_bits(),
            ink: [ink.r, ink.g, ink.b].map(encode),
        }
    }
}

/// How much room a formula takes, in em. The baseline is `ascent` below its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub(crate) width: f32,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

/// A drawn formula with its margin: `width * height` pixels with straight alpha.
pub(super) struct Bitmap {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    size: Size,
}

/// A rectangle in a drawn formula, in em from its left and its baseline, y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
}

/// Where the parts and boxes of a drawn formula are, by their numbers. A part has no place if nothing is drawn for it,
/// such as a space, or if it cannot be told from others.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Places {
    pub(crate) parts: Vec<Option<Rect>>,
    pub(crate) boxes: Vec<Rect>,
}

/// The pixels of a drawn formula, and how many are in a row. `None` if it cannot be drawn.
#[cfg(all(test, feature = "math"))]
pub(crate) fn pixels(tex: &str) -> Option<(u32, Vec<u8>)> {
    let drawn = engine::draw(tex, false, Look::new(12.0, Color::BLACK)).ok()?;
    Some((drawn.width, drawn.rgba))
}

/// Where the parts of `tex` are in its drawing.
#[cfg(all(test, feature = "math"))]
pub(crate) fn places_of(tex: &str) -> Option<Places> {
    let read = nagira_markdown::tex::Tex::read(tex);
    let look = Look::new(16.0, Color::BLACK);
    engine::draw_open(tex, read.as_ref(), true, look).ok()?.1
}

/// The formulas of these display items, each with whether it is a display formula.
pub(crate) fn of_items(items: &[Item]) -> impl Iterator<Item = (&str, bool)> {
    let formulas = items.iter().flat_map(|item| {
        let (row, table) = match item {
            Item::Row(row) => (Some(row), None),
            Item::Table(table) => (None, Some(table)),
        };
        let cells = table.into_iter();
        let cells = cells.flat_map(|table| table.head.iter().chain(table.rows.iter().flatten()));
        let in_row = row.into_iter().flat_map(|row| &row.math);
        in_row.chain(cells.flat_map(|cell| &cell.math))
    });
    formulas.map(|math| (math.tex.as_str(), math.is_display))
}

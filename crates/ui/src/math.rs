//! The formulas of Read mode.

mod cache;
#[cfg(feature = "math")]
mod engine;
#[cfg(not(feature = "math"))]
#[path = "math/no_engine.rs"]
mod engine;

use rune::Color;
use rune::color::srgb_encode;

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

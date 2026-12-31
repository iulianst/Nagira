//! The bars beside quotes.

use nagira_render::Quotes;
use rune::tok::Theme;
use rune::{El, el};

use crate::style::quote_bar_color;
use crate::view::items::INDENT;

/// How wide a bar is, in points.
pub(crate) const BAR_WIDTH: f32 = 3.0;

/// How far a bar is from what is in its quote, in points. The frame around a block with the caret has room there.
pub(crate) const BAR_GAP: f32 = 8.0;

/// How far a bar that goes on reaches into the row below, in points. So no line of light is between the two.
const OVERLAP: f32 = 1.0;

/// The bars of a row with these `quotes`, as the last children of its element: one in the indent of each quote. They
/// are only drawn. A quote that ends with the row has its bar up to `end`, and the row below begins at `next`. Both are
/// in points above the lower edge of the element.
pub(crate) fn bars(quotes: Quotes, end: f32, next: f32, t: &Theme) -> impl Iterator<Item = El> {
    let color = quote_bar_color(t);
    quotes.iter().map(move |(level, goes_on)| {
        let left = (level + 1) as f32 * INDENT - BAR_GAP - BAR_WIDTH;
        let bottom = if goes_on { next - OVERLAP } else { end };
        el().pin(Some(left), Some(0.0), None, Some(bottom))
            .w(BAR_WIDTH)
            .fill(color)
            .a11y_hidden()
    })
}

#[cfg(test)]
pub(crate) mod tests;

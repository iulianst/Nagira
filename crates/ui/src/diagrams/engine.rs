//! Runs `rune-mermaid`, which nothing else names.

use std::panic::catch_unwind;

use rune_mermaid::{DiagramStyle, MermaidError, try_render_svg_bare};

use super::picture::{Picture, read};
use crate::style::{UI_FONT_FAMILY, theme};

#[cfg(test)]
mod tests;

/// The most bytes of code.
const MAX_BYTES: usize = 32 * 1024;

/// The most bytes in a line of code. The time that the engine takes grows with the square of them.
const MAX_LINE: usize = 1_000;

/// The most bytes that the engine may write.
const MAX_SVG: usize = 4 * 1024 * 1024;

/// The most lines of text in a drawing.
pub(super) const MAX_LABELS: usize = 2_000;

/// The most characters of an unknown type that are kept to name it.
const MAX_TYPE: usize = 40;

/// The width a diagram is laid out for, in points: that of the page's text.
const WIDE_ROOM: f32 = 752.0;

/// The same for a narrow page.
const NARROW_ROOM: f32 = 360.0;

/// What the engine takes off its `max_width` for a card around the drawing, in points.
const CARD_PADDING: f32 = 34.0;

/// What a drawing depends on, apart from its code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Look {
    pub(crate) dark: bool,
    pub(crate) narrow: bool,
}

/// Why a diagram stays code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Failure {
    /// The engine does not know this type.
    Type(String),
    TooLarge,
    /// No line can be read. This is the first, counted from 1.
    Line(usize),
    Other,
}

/// Whether the engine may get `source`.
pub(super) fn check(source: &str) -> Result<(), Failure> {
    let is_too_long = |line: &str| line.len() > MAX_LINE;
    // The length of all goes first, so that a huge text is not read.
    if source.len() > MAX_BYTES || source.split(['\n', '\r']).any(is_too_long) {
        return Err(Failure::TooLarge);
    }
    Ok(())
}

/// Draws `source`. This can take seconds, so it runs on a thread of its own.
pub(super) fn draw(source: &str, look: Look) -> Result<Picture, Failure> {
    check(source)?;
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    // The engine catches only the panics of its own layout.
    catch_unwind(|| draw_checked(&source, look)).unwrap_or_else(|_| {
        tracing::warn!("a diagram ended in a panic");
        Err(Failure::Other)
    })
}

fn draw_checked(source: &str, look: Look) -> Result<Picture, Failure> {
    let svg = try_render_svg_bare(source, &style(look)).map_err(failure)?;
    if svg.len() > MAX_SVG {
        return Err(Failure::TooLarge);
    }
    read(&svg).inspect_err(|err| {
        if *err == Failure::Other {
            tracing::warn!("the drawing of a diagram has something unknown");
        }
    })
}

/// The colors and the font of the page.
fn style(look: Look) -> DiagramStyle {
    let room = if look.narrow { NARROW_ROOM } else { WIDE_ROOM };
    // The page makes a wide drawing smaller, not the engine.
    let mut style = DiagramStyle::neutral(look.dark).min_scale(1.0);
    style.text = theme(look.dark).text;
    style.font = style.font.family(UI_FONT_FAMILY);
    style.max_width = room + CARD_PADDING;
    style
}

fn failure(err: MermaidError) -> Failure {
    match err {
        MermaidError::UnsupportedDiagram { header } => {
            Failure::Type(header.chars().take(MAX_TYPE).collect())
        }
        MermaidError::ItemLimitExceeded { .. }
        | MermaidError::DepthLimitExceeded { .. }
        | MermaidError::LayoutLimitExceeded { .. } => Failure::TooLarge,
        MermaidError::NoItems {
            line: Some(line), ..
        } => Failure::Line(line),
        _ => Failure::Other,
    }
}

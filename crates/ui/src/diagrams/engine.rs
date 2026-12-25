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

/// The types with long dashed lines that get a lower limit. The engine writes up to 10,000 strokes for each line, and
/// for each half of one that a label splits. The dotted links of a flowchart and the lanes of a Git graph can be as
/// long, and take up to 1.1 GB with `MAX_ITEMS`.
const DASHED_TYPES: [&str; 6] = [
    "sequenceDiagram",
    "block",
    "block-beta",
    "classDiagram",
    "erDiagram",
    "requirementDiagram",
];

/// The most items in one of them. With the engine's own limit a small text took 1.8 GB. With this one the worst found
/// takes 610 MB.
const MAX_DASHED_ITEMS: usize = 100;

/// The most items in any other diagram, which is what the engine allows by itself.
const MAX_ITEMS: usize = 400;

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
    /// The engine does not know this type. It can be shown in a line of text: it is short and not empty, and has no line
    /// breaks, no signs that turn the direction of the text and none that would not be seen.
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
    let svg = svg(source, &style(look)).map_err(failure)?;
    if svg.len() > MAX_SVG {
        return Err(Failure::TooLarge);
    }
    read(&svg).inspect_err(|err| {
        if *err == Failure::Other {
            tracing::warn!("the drawing of a diagram has something unknown");
        }
    })
}

/// Runs the engine. The type of a diagram is only known from it, so all get the lower limit first.
fn svg(source: &str, style: &DiagramStyle) -> Result<String, MermaidError> {
    match try_render_svg_bare(source, &style.max_items(MAX_DASHED_ITEMS)) {
        Err(MermaidError::ItemLimitExceeded { diagram, .. })
            if !DASHED_TYPES.contains(&diagram.as_str()) =>
        {
            try_render_svg_bare(source, &style.max_items(MAX_ITEMS))
        }
        result => result,
    }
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
        // The code starts with a semicolon, so there is no type to name.
        MermaidError::UnsupportedDiagram { header } if header.is_empty() => Failure::Other,
        MermaidError::UnsupportedDiagram { header } => Failure::Type(type_name(&header)),
        MermaidError::ItemLimitExceeded { .. }
        | MermaidError::DepthLimitExceeded { .. }
        | MermaidError::LayoutLimitExceeded { .. } => Failure::TooLarge,
        MermaidError::NoItems {
            line: Some(line), ..
        } => Failure::Line(line),
        _ => Failure::Other,
    }
}

/// `header`, the first word of a diagram, fit to be shown. What it must not have is replaced and not left out, since it
/// can be all that is wrong with the type.
fn type_name(header: &str) -> String {
    let shown = |sign: char| {
        if sign.is_control() || turns_or_breaks(sign) || is_unseen(sign) {
            char::REPLACEMENT_CHARACTER
        } else {
            sign
        }
    };
    header.chars().take(MAX_TYPE).map(shown).collect()
}

/// Whether `sign` is a line break, or a mark, embedding or isolate of the Unicode bidirectional algorithm.
fn turns_or_breaks(sign: char) -> bool {
    matches!(
        sign,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// Whether `sign` is a soft hyphen, a space without a width or another mark for the layout. The two joiners are not
/// among them, since some scripts and emoji need them.
fn is_unseen(sign: char) -> bool {
    matches!(
        sign,
        '\u{ad}' | '\u{200b}' | '\u{2060}'..='\u{2065}' | '\u{206a}'..='\u{206f}' | '\u{feff}'
    )
}

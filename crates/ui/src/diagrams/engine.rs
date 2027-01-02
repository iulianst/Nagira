//! Runs `rune-mermaid`, which nothing else names.

use std::panic::catch_unwind;

use nagira_markdown::flowchart::{self, Limits, Unread};
use rune::TextStyle;
use rune_mermaid::{DiagramStyle, DrawingModel, Hover, MermaidError, try_prepare_drawing};

use super::picture::{Picture, read};
use super::places::places;
use crate::style::{UI_FONT_FAMILY, theme};

mod backslash;

#[cfg(test)]
mod agree_tests;
#[cfg(test)]
mod tests;

/// The most bytes of code.
const MAX_BYTES: usize = 32 * 1024;

/// The most bytes in a line of code. The time that the engine takes grows with the square of them.
const MAX_LINE: usize = 1_000;

/// The most items in a diagram, which is what the engine allows by itself.
const MAX_ITEMS: usize = 400;

/// The most subgraphs within each other, which is what the engine allows by itself.
const MAX_DEPTH: usize = 8;

/// What the reader of flowcharts gets: what the engine itself allows.
pub(crate) const LIMITS: Limits = Limits {
    bytes: MAX_BYTES,
    line: MAX_LINE,
    items: MAX_ITEMS,
    depth: MAX_DEPTH,
};

/// The most bytes that the engine may write.
const MAX_SVG: usize = 4 * 1024 * 1024;

/// The most lines of text in a drawing. The first frame that shows so many, all different, takes about 40 ms.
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
    /// A flowchart without a box, all of which is understood.
    NoBoxes,
    /// Nothing but blank lines and comments.
    NoCode,
    Other,
}

impl Failure {
    /// The line that it is about, or else the first.
    pub(crate) fn line(&self) -> usize {
        match self {
            Self::Line(line) => *line,
            Self::Type(_) | Self::TooLarge | Self::NoBoxes | Self::NoCode | Self::Other => 1,
        }
    }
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

/// The font of the texts of a flowchart. That of an arrow is smaller than that of a box.
pub(crate) fn text_font(is_of_arrow: bool) -> TextStyle {
    let look = Look {
        dark: false,
        narrow: false,
    };
    let font = style(look).font;
    if is_of_arrow {
        TextStyle {
            size: font.size - 1.0,
            line_height: (font.line_height - 2.0).max(0.0),
            ..font
        }
    } else {
        font
    }
}

/// Why the flowchart `source` has nothing to draw, if that is no fault: a first box can be made in it.
pub(crate) fn emptiness(source: &str) -> Option<Failure> {
    match flowchart::read(source, &LIMITS) {
        Ok(chart) if chart.boxes().is_empty() && chart.unknown_lines().is_empty() => {
            Some(Failure::NoBoxes)
        }
        Err(Unread::Empty) => Some(Failure::NoCode),
        _ => None,
    }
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
    let copy = backslash::hide(source);
    let shown = |text: String| match copy {
        Some(_) => backslash::show(&text),
        None => text,
    };
    let given = copy.as_deref().unwrap_or(source);
    let drawing = drawing(given, look).map_err(|err| match failure(err, shown) {
        failure @ (Failure::Line(_) | Failure::Other) => emptiness(source).unwrap_or(failure),
        failure => failure,
    })?;
    let svg = drawing.to_svg_bare();
    if svg.len() > MAX_SVG {
        return Err(Failure::TooLarge);
    }
    let mut picture = read(&shown(svg)).inspect_err(|err| {
        if *err == Failure::Other {
            tracing::warn!("the drawing of a diagram has something unknown");
        }
    })?;
    if let Ok(chart) = flowchart::read(source, &LIMITS) {
        let tree = drawing.draw(|_| Vec::new()).el;
        picture.places = places(&tree, &chart, &picture);
        picture.unknown = chart.unknown_lines().len();
        if let Some(places) = &picture.places {
            picture.bytes += places.bytes();
        } else {
            tracing::warn!("a flowchart has other boxes or arrows than its drawing");
        }
    }
    Ok(picture)
}

/// Runs the engine.
fn drawing(source: &str, look: Look) -> Result<DrawingModel, MermaidError> {
    let style = style(look);
    try_prepare_drawing(source, &style.max_items(MAX_ITEMS), Hover::Off, style.text)
}

/// The elements that `source` is drawn as.
#[cfg(test)]
pub(super) fn prepared(source: &str, look: Look) -> rune::El {
    let drawing = drawing(source, look).expect("a drawing");
    drawing.draw(|_| Vec::new()).el
}

/// The colors and the font of the page.
pub(super) fn style(look: Look) -> DiagramStyle {
    let room = if look.narrow { NARROW_ROOM } else { WIDE_ROOM };
    // The page makes a wide drawing smaller, not the engine.
    let mut style = DiagramStyle::neutral(look.dark).min_scale(1.0);
    style.text = theme(look.dark).text;
    style.font = style.font.family(UI_FONT_FAMILY);
    style.max_width = room + CARD_PADDING;
    style
}

/// Why the engine failed. `shown` turns what it names back into what the code has.
fn failure(err: MermaidError, shown: impl Fn(String) -> String) -> Failure {
    match err {
        // The code starts with a semicolon, so there is no type to name.
        MermaidError::UnsupportedDiagram { header } if header.is_empty() => Failure::Other,
        MermaidError::UnsupportedDiagram { header } => Failure::Type(type_name(&shown(header))),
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

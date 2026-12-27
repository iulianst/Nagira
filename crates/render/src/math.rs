//! The formulas in the display items, which only Read mode has.

use nagira_core::ByteRange;
use nagira_markdown::{Inline, parse_for_reading};

use crate::flat::Addresses;
use crate::{Item, Role, Row, Style, inline_row, items};

/// A formula within a display text, which has its source in its place.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Math {
    /// Byte offsets into the text.
    pub range: ByteRange,
    /// Its LaTeX, without the signs around it.
    pub tex: String,
    /// Whether it is written to stand on its own (`$$`, or a `math` code block).
    pub is_display: bool,
}

/// The display items of a document for Read mode, with its formulas.
#[must_use]
pub fn reading_items(text: &str) -> Vec<Item> {
    items(&parse_for_reading(text))
}

/// Adds the rows of a paragraph: one, or more when it has `$$` formulas, which have a row each. One within another
/// inline, such as a link, stays in the text.
pub(crate) fn push_paragraph(
    depth: u32,
    source: ByteRange,
    inlines: &[Inline<'_>],
    addresses: &mut Addresses,
    out: &mut Vec<Item>,
) {
    if !inlines.iter().any(is_display) {
        out.push(Item::Row(inline_row(
            Role::Paragraph,
            depth,
            source,
            inlines,
            addresses,
        )));
        return;
    }
    for part in inlines.split_inclusive(is_display) {
        let (formula, words) = match part.split_last() {
            Some((
                Inline::Math {
                    tex,
                    source: written,
                    is_display: true,
                },
                words,
            )) => (Some(formula_row(depth, source, tex, written)), words),
            _ => (None, part),
        };
        out.extend(words_row(depth, source, words, addresses).map(Item::Row));
        out.extend(formula.map(Item::Row));
    }
}

fn is_display(inline: &Inline<'_>) -> bool {
    matches!(
        inline,
        Inline::Math {
            is_display: true,
            ..
        }
    )
}

/// The row of a formula that is `written` so in the document.
fn formula_row(depth: u32, source: ByteRange, tex: &str, written: &str) -> Row {
    Row {
        role: Role::Formula,
        depth,
        text: written.to_owned(),
        spans: Vec::new(),
        images: Vec::new(),
        math: vec![whole(written, tex)],
        links: Vec::new(),
        name: None,
        source,
        boxes: Vec::new(),
        language: None,
        tag: None,
    }
}

/// The row of the text beside a formula, without the spaces and line breaks at its edges. `None` when nothing is left.
/// Wider spaces beside words stay, such as those of `&emsp;`: they are there to be seen.
fn words_row(
    depth: u32,
    source: ByteRange,
    words: &[Inline<'_>],
    addresses: &mut Addresses,
) -> Option<Row> {
    let first = words.iter().position(has_words)?;
    let last = words.iter().rposition(has_words)?;
    let mut words = words[first..=last].to_vec();
    if let Some(Inline::Text(text)) = words.first_mut() {
        *text = text.trim_ascii_start().to_owned().into();
    }
    if let Some(Inline::Text(text)) = words.last_mut() {
        *text = text.trim_ascii_end().to_owned().into();
    }
    let row = inline_row(Role::Paragraph, depth, source, &words, addresses);
    // Wide spaces alone would be a blank line. The box of code can be seen.
    let is_blank = row.text.trim().is_empty() && row.spans.iter().all(|s| s.style != Style::Code);
    (!is_blank).then_some(row)
}

/// Whether `inline` has more than spaces and line breaks. A link without a text has not.
fn has_words(inline: &Inline<'_>) -> bool {
    match inline {
        Inline::Text(text) => !text.trim_ascii().is_empty(),
        Inline::Emphasis { inlines }
        | Inline::Strong { inlines }
        | Inline::Strikethrough { inlines }
        | Inline::Link { inlines, .. } => inlines.iter().any(has_words),
        Inline::Html(_) | Inline::Code(_) | Inline::Image { .. } | Inline::Math { .. } => true,
    }
}

/// The formula that a code block with this `info` and `text` is, if its language is `math`.
pub(crate) fn of_code(info: Option<&str>, text: &str) -> Option<Math> {
    let is_math = info?.split_whitespace().next() == Some("math");
    (is_math && !text.trim().is_empty()).then(|| whole(text, text))
}

/// A formula with a line of its own that is all of `text`.
fn whole(text: &str, tex: &str) -> Math {
    Math {
        range: ByteRange::new(0, text.len() as u32),
        tex: tex.to_owned(),
        is_display: true,
    }
}

#[cfg(test)]
mod tests;

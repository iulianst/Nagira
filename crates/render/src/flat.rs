//! Flattens inlines to the text that shows them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use nagira_core::ByteRange;
use nagira_markdown::Inline;

use crate::{Cell, Image, Link, MAX_LINKS, Math, Span, Style, image_text};

/// The addresses that were borrowed from the document so far, by where they stand in it. The links and images that get
/// theirs from one definition share it: a copy for each would fill the memory.
#[derive(Default)]
pub(crate) struct Addresses(HashMap<*const str, Arc<str>>);

impl Addresses {
    /// An owned address is one of its own. The parser limits how much of those it makes from definitions.
    #[expect(clippy::ptr_arg, reason = "only a borrowed address stays where it is")]
    fn shared(&mut self, dest: &Cow<'_, str>) -> Arc<str> {
        match dest {
            Cow::Borrowed(dest) => {
                let place = std::ptr::from_ref(*dest);
                let known = self.0.entry(place).or_insert_with(|| Arc::from(*dest));
                Arc::clone(known)
            }
            Cow::Owned(dest) => Arc::from(dest.as_str()),
        }
    }
}

/// Flattens inlines to display text plus the styled spans, images, formulas and links keyed into that text.
pub(crate) fn flatten(inlines: &[Inline<'_>], addresses: &mut Addresses) -> Cell {
    let mut cell = Cell::default();
    flatten_into(inlines, addresses, &mut cell);
    cell
}

fn flatten_into(inlines: &[Inline<'_>], addresses: &mut Addresses, cell: &mut Cell) {
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Html(t) => cell.text.push_str(t),
            Inline::Code(code) => {
                let start = cell.text.len();
                cell.text.push_str(code);
                cell.spans.push(Span {
                    range: range_from(start, cell),
                    style: Style::Code,
                });
            }
            Inline::Emphasis { inlines } => styled(inlines, addresses, cell, Style::Emphasis),
            Inline::Strong { inlines } => styled(inlines, addresses, cell, Style::Strong),
            Inline::Strikethrough { inlines } => {
                styled(inlines, addresses, cell, Style::Strikethrough);
            }
            Inline::Link { dest, inlines } => {
                let start = cell.text.len();
                styled(inlines, addresses, cell, Style::Link);
                let range = range_from(start, cell);
                // Without a text there is nothing to click.
                if !range.is_empty() && !dest.is_empty() && cell.links.len() < MAX_LINKS {
                    let dest = addresses.shared(dest);
                    cell.links.push(Link { range, dest });
                }
            }
            Inline::Image { dest, alt } => {
                let start = cell.text.len();
                cell.text.push_str(&image_text(alt));
                cell.images.push(Image {
                    range: range_from(start, cell),
                    dest: addresses.shared(dest),
                    alt: alt.to_string(),
                });
            }
            Inline::Math {
                tex,
                source,
                is_display,
            } => {
                let start = cell.text.len();
                cell.text.push_str(&source.replace('\n', " "));
                cell.math.push(Math {
                    range: range_from(start, cell),
                    tex: tex.clone(),
                    is_display: *is_display,
                });
            }
        }
    }
}

/// Flattens an inline's children, wrapping the result in one styled span.
fn styled(inlines: &[Inline<'_>], addresses: &mut Addresses, cell: &mut Cell, style: Style) {
    let start = cell.text.len();
    flatten_into(inlines, addresses, cell);
    cell.spans.push(Span {
        range: range_from(start, cell),
        style,
    });
}

/// From `start` to the end of the text so far.
fn range_from(start: usize, cell: &Cell) -> ByteRange {
    ByteRange::new(start as u32, cell.text.len() as u32)
}

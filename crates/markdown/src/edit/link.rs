//! The command that makes text a link, and changes or takes off the one that is there.

mod address;
mod block;

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, is_break};

use super::beside::{Made, Plan, keep_formulas};
use super::format::word_in;
use super::paragraph::Paragraph;
use super::shown::{MarkKind, Reading};
use super::{Edited, Kept, Shifted, Spot, changed, insert_alone, insert_on_row};
use crate::pieces::{Piece, PieceKind, Split};
use block::{Block, Form};

/// What the form for a link starts with.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LinkParts {
    /// The text that is or becomes a link, in one line. An image in it is [`super::IMAGE`]. Empty when there is
    /// no text at the caret.
    pub text: String,
    /// The address: that of the link, or of the first one in the text that becomes one. Otherwise empty.
    pub address: String,
    /// Whether there is a link.
    pub is_link: bool,
    /// Whether the address can be changed. That of a link with a label is in a definition, which other links can
    /// have too.
    pub has_own_address: bool,
}

/// What the command works on.
enum Target<'a> {
    /// The text of a paragraph or heading, which can be in a link.
    Text { start: usize, block: Block<'a> },
    /// A place without a word, where a link is put in.
    Place,
}

/// The link that `range` is in, or the text there that can become one: what is selected, or the word around the
/// caret. Links and inline code are taken whole. `None` if a link cannot be there, as in code or over several
/// blocks.
#[must_use]
pub fn link_at(text: &str, split: &Split, range: ByteRange) -> Option<LinkParts> {
    let Target::Text { block, .. } = target(text, split, range)? else {
        return Some(LinkParts {
            has_own_address: true,
            ..LinkParts::default()
        });
    };
    let link = block.link();
    let has_own_address = link
        .as_ref()
        .is_none_or(|(form, _)| *form != Form::Reference);
    let is_link = link.is_some();
    let address = link.map(|(_, address)| address);
    Some(LinkParts {
        text: block.label(),
        address: address
            .or_else(|| block.first_address())
            .unwrap_or_default(),
        is_link,
        has_own_address,
    })
}

/// Makes what [`link_at`] gives a link with the text `label` to `address`, or changes the link. The part of the
/// text that stays keeps its bytes, and a title stays. An empty `label` stands for the address. An empty
/// `address` takes the link off. The address of a link with a label does not change. The link's text is
/// selected after it, or the caret is at its end if nothing was selected. `None` if nothing changes, or if
/// Markdown has no form for it, as for a single bracket in the text.
#[must_use]
pub fn set_link(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
    label: &str,
    address: &str,
) -> Option<Shifted> {
    let address: String = address.trim().chars().filter(|c| !is_break(*c)).collect();
    let label = label.replace("\r\n", " ").replace(is_break, " ");
    // One that only touches the range can be a table, whose formulas would count as new ones.
    let pieces = if let Some(piece) = piece_with(text, split, range) {
        piece..piece + 1
    } else {
        let pieces = &split.pieces;
        let first = pieces.partition_point(|piece| piece.range.end < range.start);
        let last = pieces.partition_point(|piece| piece.range.start <= range.end);
        first..last.max(first)
    };
    // Text that stays is not typed, so no formula is made of it.
    let linked = Linked::of(text, split, range, &label, &address);
    let is_same = linked.as_ref().is_some_and(|linked| linked.is_same);
    let typed: &[&str] = if is_same {
        &[&address]
    } else {
        &[&label, &address]
    };
    let plan = Plan {
        pieces,
        gone: linked.as_ref().map_or(range, |linked| linked.gone),
        // Without a text that is one, a link is put in beside the others.
        linked: Some(
            linked.map_or(ByteRange::new(range.start, range.start), |linked| {
                linked.text
            }),
        ),
        typed,
        kept: &Kept::default(),
        made: Made::IfKept,
    };
    keep_formulas(text, split, &plan, &|ground| {
        let range = ground.range(range);
        link_to(ground.text, ending, ground.split, range, &label, &address)
    })
}

/// The text that becomes a link or is one. It can be in a link that only the caret is in.
struct Linked {
    text: ByteRange,
    /// What of it goes when it gets the other text.
    gone: ByteRange,
    /// Whether that is the one it has.
    is_same: bool,
}

impl Linked {
    fn of(text: &str, split: &Split, range: ByteRange, label: &str, address: &str) -> Option<Self> {
        let Target::Text { start, block } = target(text, split, range)? else {
            return None;
        };
        let here = |range: Range<usize>| {
            ByteRange::new((start + range.start) as u32, (start + range.end) as u32)
        };
        Some(Self {
            text: here(block.place()),
            gone: here(block.gone(own_label(&block, label, address))),
            is_same: label == block.label(),
        })
    }
}

/// `label` as `block` gets it. The address stands for an empty one.
fn own_label<'a>(block: &Block<'_>, label: &'a str, address: &'a str) -> &'a str {
    // Text that is as the form showed it keeps its spaces: inline code can start with one.
    if label == block.label() {
        label
    } else {
        trimmed(label, address)
    }
}

/// `label` without spaces around it, or `address` if nothing is left.
fn trimmed<'a>(label: &'a str, address: &'a str) -> &'a str {
    match label.trim_matches(' ') {
        "" => address,
        label => label,
    }
}

/// As [`set_link`], in a text whose formulas hold. The label and the address have one line.
fn link_to(
    text: &str,
    ending: LineEnding,
    split: &Split,
    range: ByteRange,
    label: &str,
    address: &str,
) -> Option<Shifted> {
    let Target::Text { start, block } = target(text, split, range)? else {
        let label = trimmed(label, address);
        return put_in(text, ending, split, range.start, label, address);
    };
    let label = own_label(&block, label, address);
    let old = block.source.clone();
    let new = change(block, label, address)?;
    if new.source == old {
        return None;
    }
    let place = new.place();
    let edited = changed(&old, start, &new.source, place.end);
    let end = edited.caret;
    let start = if range.is_empty() {
        end
    } else {
        (start + place.start) as u32
    };
    Some(Shifted {
        edited,
        range: ByteRange::new(start, end),
    })
}

/// The block with its text as the link that was asked for.
fn change<'a>(mut block: Block<'a>, label: &str, address: &str) -> Option<Block<'a>> {
    let has_other_label = block.label() != label;
    let link = block.link();
    if address.is_empty() {
        link?;
        block.unwrap()?;
        if has_other_label && !label.is_empty() {
            block.relabel(label)?;
        }
        return Some(block);
    }
    match link {
        None => block.wrap(address)?,
        Some((Form::Reference, _)) if has_other_label => block.expand_label()?,
        Some((Form::Inline, old)) if old != address => block.readdress(address)?,
        Some((Form::Reference | Form::Inline, _)) => {}
        Some((Form::Address, old)) => {
            if old == address && !has_other_label {
                return Some(block);
            }
            if label == address && block.replace_address(address).is_some() {
                return Some(block);
            }
            block.expand_address(address)?;
        }
    }
    if has_other_label {
        block.relabel(label)?;
    }
    Some(block)
}

/// Puts a new link at a caret without a word around it.
fn put_in(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
    label: &str,
    address: &str,
) -> Option<Shifted> {
    if address.is_empty() {
        return None;
    }
    let link = Block::of_link(label, address, &split.definitions)?;
    let place = link.place();
    let new = link.source.as_ref();
    let words = |piece: usize| split.pieces[piece].kind.has_words();
    let spot = Spot::find(text, ending, split, caret);
    let edited = match spot {
        Some(at) if words(at.piece) => {
            let paragraph = Paragraph::new(at);
            let place = caret as usize - paragraph.start;
            let count = paragraph.characters(ByteRange::new(caret, caret)).start;
            let mut block = Block::new(&paragraph, count..count);
            block.put_in(place, new)?;
            changed(
                paragraph.source,
                paragraph.start,
                &block.source,
                place + new.len(),
            )
        }
        Some(at) => insert_alone(at, ByteRange::new(caret, caret), new, &Kept::default())?,
        None => insert_on_row(text, ending, split, caret, new, &Kept::default())?,
    };
    // The caret is after the link: go back to the end of its text.
    let end = edited.caret - (new.len() - place.end) as u32;
    Some(Shifted {
        edited: Edited {
            caret: end,
            ..edited
        },
        range: ByteRange::new(end, end),
    })
}

/// The piece that `range` is in. `None` if it is in several, or a caret in none.
fn piece_with(text: &str, split: &Split, range: ByteRange) -> Option<usize> {
    if range.is_empty() {
        let at = Spot::find(text, LineEnding::Lf, split, range.start)?;
        return Some(at.piece);
    }
    let pieces = &split.pieces;
    let first = pieces.partition_point(|piece| piece.range.end <= range.start);
    let last = pieces.partition_point(|piece| piece.range.start < range.end);
    (last == first + 1).then_some(first)
}

fn target<'a>(text: &'a str, split: &'a Split, range: ByteRange) -> Option<Target<'a>> {
    let Some(piece) = piece_with(text, split, range) else {
        return range.is_empty().then_some(Target::Place);
    };
    let Piece { content, kind, .. } = split.pieces[piece];
    // In a marker there is no place for text.
    if range.is_empty() && (range.start < content.start || content.end < range.start) {
        return None;
    }
    match kind {
        kind if kind.has_words() => {}
        PieceKind::Empty if range.is_empty() => return Some(Target::Place),
        _ => return None,
    }
    let paragraph = Paragraph::of(text, split, piece);
    let selected = paragraph.characters(range);
    let words = if range.is_empty() {
        let at = selected.start;
        match link_beside(&paragraph.reading, at).or_else(|| word_in(&paragraph.reading, at)) {
            Some(words) => words,
            None if is_in_whole(&paragraph.reading, at) => return None,
            None => return Some(Target::Place),
        }
    } else {
        let shown = &paragraph.reading.shown;
        let first = selected.clone().find(|&at| !shown[at].is_gap())?;
        let last = selected.clone().rfind(|&at| !shown[at].is_gap())?;
        first..last + 1
    };
    let words = with_wholes(&paragraph.reading, words);
    Some(Target::Text {
        start: paragraph.start,
        block: Block::new(&paragraph, words),
    })
}

/// The characters of the link that a caret before character `at` is in or beside.
fn link_beside(reading: &Reading<'_>, at: usize) -> Option<Range<usize>> {
    let link_of = |at: usize| reading.shown.get(at)?.link;
    let link = at
        .checked_sub(1)
        .and_then(link_of)
        .or_else(|| link_of(at))?;
    let marks = &reading.marks[link];
    Some(reading.characters_in(marks.open.end..marks.close.start))
}

/// Whether a caret before character `at` is inside inline code or HTML, where nothing can be put in.
fn is_in_whole(reading: &Reading<'_>, at: usize) -> bool {
    let mut wholes = wholes(reading);
    wholes.any(|whole| whole.start < at && at < whole.end)
}

/// The characters of each piece of inline code and HTML and of each link. Only all of it can be in a link.
fn wholes(reading: &Reading<'_>) -> impl Iterator<Item = Range<usize>> {
    let marks = reading.marks.iter();
    let marks = marks.filter(|marks| matches!(marks.kind, MarkKind::Code | MarkKind::Link));
    let marks = marks.map(|marks| marks.open.end..marks.close.start);
    let html = reading.html.iter().cloned();
    marks.chain(html).map(|range| reading.characters_in(range))
}

/// `text` with all of the inline code, HTML and links that it has a part of.
fn with_wholes(reading: &Reading<'_>, text: Range<usize>) -> Range<usize> {
    let mut out = text;
    // Code in a link comes after it, and is in it already then.
    for whole in wholes(reading) {
        if whole.start < out.end && out.start < whole.end {
            out = out.start.min(whole.start)..out.end.max(whole.end);
        }
    }
    out
}

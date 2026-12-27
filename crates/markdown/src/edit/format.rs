//! The commands that format text: bold, italic, struck and inline code.

mod layout;
mod near;
mod restyle;
mod rewritten;

use std::ops::Range;

use nagira_core::ByteRange;

use super::beside::Own;
use super::paragraph::Paragraph;
use super::shown::{MarkKind, Reading, Shown};
use super::{Formats, Kept, Shifted, Spot, State};
use crate::pieces::{Piece, PieceKind, Split};
pub(super) use near::Near;
use restyle::{Restyle, Turn};
use rewritten::Rewritten;

/// A format that a command gives to text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    /// Bold text.
    Strong,
    /// Italic text.
    Emphasis,
    /// Struck text.
    Strikethrough,
    /// Inline code. An escape or entity in it becomes the character that it stands for.
    Code,
}

impl Format {
    fn kind(self) -> MarkKind {
        match self {
            Self::Strong => MarkKind::Strong,
            Self::Emphasis => MarkKind::Emphasis,
            Self::Strikethrough => MarkKind::Strikethrough,
            Self::Code => MarkKind::Code,
        }
    }

    /// Whether `shown` has it.
    fn is_on(self, shown: &Shown<'_>) -> bool {
        let [strong, emphasis, struck] = shown.formats;
        let marks = match self {
            Self::Strong => strong,
            Self::Emphasis => emphasis,
            Self::Strikethrough => struck,
            Self::Code => shown.code,
        };
        marks.is_some()
    }

    /// The marks that make it. The first ones are written where the document has none.
    fn marks(self) -> &'static [&'static str] {
        match self {
            Self::Strong => &["**", "__"],
            Self::Emphasis => &["*", "_"],
            Self::Strikethrough => &["~~", "~"],
            Self::Code => &["`"],
        }
    }

    fn default_mark(self) -> &'static str {
        self.marks()[0]
    }
}

/// The state of the command for `format` with `range` selected, or for the word around the caret if it is
/// empty. Without such a word the command changes the format of the text typed next, which
/// [`formats_at`] gives: then this has the state for a caret that has just come there.
///
/// The format is on when all the selected text has it, spaces aside, or all that Markdown can give it to.
#[must_use]
pub fn format_state(text: &str, split: &Split, range: ByteRange, format: Format) -> State {
    if let Some(range) = target(text, split, range) {
        return state(
            text,
            split,
            range,
            format,
            &mut Near::new(text, split, format),
        );
    }
    if !range.is_empty() {
        return State::default();
    }
    typed_next(text, split, range.start).map_or(State::default(), |formats| State {
        is_on: formats.has(format),
        can_apply: true,
    })
}

/// Whether `caret` is inside a word, which the commands for text then work on.
#[must_use]
pub fn has_word_at(text: &str, split: &Split, caret: u32) -> bool {
    word_at(text, split, caret).is_some()
}

/// Gives `format` to the text in `range`, or takes it off when it is on, as [`format_state`] says. An empty
/// range stands for the word around it. Code, HTML, tables, rules and source stay as they are, and so does
/// text that has no form in Markdown with the format. The selection stays on the same characters. `None`
/// if nothing changes.
#[must_use]
pub fn set_format(text: &str, split: &Split, range: ByteRange, format: Format) -> Option<Shifted> {
    set_format_like(range, Near::new(text, split, format))
}

/// As [`set_format`], in the text of `near` and with its marks.
pub(super) fn set_format_like(range: ByteRange, mut near: Near<'_>) -> Option<Shifted> {
    let (text, split, format) = (near.text, near.split, near.format);
    let target = target(text, split, range)?;
    let state = state(text, split, target, format, &mut near.clone());
    if !state.can_apply {
        return None;
    }
    let turn = if state.is_on { Turn::Off } else { Turn::On };
    let mut new = Rewritten::new(text, range);
    for piece in words_in(split, target) {
        let own = Own::new(text, split, piece, target);
        let restyle = restyle(&own, target, format);
        let written = restyle.turn(turn, piece, &mut near);
        let settled = written.and_then(|written| Some((own.settle(&written.source)?, written)));
        if let Some(((source, moves), written)) = settled {
            let Piece { range, .. } = &split.pieces[piece];
            let lines = range.start as usize..range.end as usize;
            new.replace(lines.clone(), &source, |at, is_start| {
                let at = own.place(lines.start + at, is_start);
                moves.at(restyle.place(&written, at, is_start))
            });
        }
        near.pass(restyle.last_mark());
    }
    new.finish()
}

/// The formats that text typed at `caret` gets, after an edit that left `kept`. None of them in a piece
/// without formatted text, such as code.
#[must_use]
pub fn formats_at(at: Spot<'_>, caret: u32, kept: &Kept) -> Formats {
    let has_words = at.piece().kind.has_words();
    let has_formats = has_words || at.piece().kind == PieceKind::Empty;
    match kept.formats {
        _ if !has_formats => Formats::default(),
        Some(formats) => formats,
        None if has_words => {
            let caret = ByteRange::new(caret, caret);
            Paragraph::new(at).formats_typed(caret)
        }
        None => Formats::default(),
    }
}

impl Formats {
    /// Whether `format` is one of them.
    #[must_use]
    pub fn has(self, format: Format) -> bool {
        match format {
            Format::Strong => self.strong.is_some(),
            Format::Emphasis => self.emphasis.is_some(),
            Format::Strikethrough => self.strikethrough.is_some(),
            Format::Code => self.code == Some(true),
        }
    }

    /// The formats with `format` added, or without it if it is there. Text typed at `caret` gets the marks
    /// that the document uses nearby. The caret can be in an empty row, which is in no piece.
    #[must_use]
    pub fn switched(self, format: Format, text: &str, split: &Split, caret: u32) -> Self {
        let mut out = self;
        let mark = match format {
            Format::Strong => &mut out.strong,
            Format::Emphasis => &mut out.emphasis,
            Format::Strikethrough => &mut out.strikethrough,
            Format::Code => {
                out.code = Some(!self.has(Format::Code));
                return out;
            }
        };
        *mark = match *mark {
            Some(_) => None,
            None => Some(mark_for_typing(format, text, split, caret)),
        };
        out
    }
}

/// The mark for text typed at `caret`. Next to a letter it is not `_`, which does not work inside a word.
fn mark_for_typing(format: Format, text: &str, split: &Split, caret: u32) -> &'static str {
    let is_letter = |character: Option<char>| character.is_some_and(char::is_alphanumeric);
    let (before, after) = text.split_at(caret as usize);
    let next = split
        .pieces
        .partition_point(|piece| piece.range.end <= caret);
    let is_inside = |piece: &Piece| piece.range.start <= caret;
    let mut near = Near::new(text, split, format);
    let mark = if split.pieces.get(next).is_some_and(is_inside) {
        near.mark_inside(next)
    } else {
        near.mark(next)
    };
    let is_in_word = is_letter(before.chars().next_back()) || is_letter(after.chars().next());
    if is_in_word && mark.starts_with('_') {
        format.default_mark()
    } else {
        mark
    }
}

/// The formats of text typed at `caret`. `None` where there is no formatted text.
fn typed_next(text: &str, split: &Split, caret: u32) -> Option<Formats> {
    // The line ending does not matter: nothing is written.
    let ending = nagira_core::newline::LineEnding::Lf;
    let Some(at) = Spot::find(text, ending, split, caret) else {
        return Some(Formats::default());
    };
    let kind = at.piece().kind;
    let has_formats = kind.has_words() || kind == PieceKind::Empty;
    has_formats.then(|| formats_at(at, caret, &Kept::default()))
}

/// The state of the command for the text in `range`, which is not empty.
fn state(
    text: &str,
    split: &Split,
    range: ByteRange,
    format: Format,
    near: &mut Near<'_>,
) -> State {
    let mut has_some = false;
    let mut lacks_some = false;
    for piece in words_in(split, range) {
        let own = Own::new(text, split, piece, range);
        let restyle = restyle(&own, range, format);
        let coverage = restyle.coverage();
        has_some |= coverage.has_some;
        lacks_some |= coverage.lacks_some;
        if coverage.lacks_some && restyle.can_turn(Turn::On, piece, near) {
            return State {
                is_on: false,
                can_apply: true,
            };
        }
    }
    let mut pieces = words_in(split, range);
    let can_apply = has_some
        && pieces.any(|piece| {
            let own = Own::new(text, split, piece, range);
            restyle(&own, range, format).can_turn(Turn::Off, piece, near)
        });
    State {
        // What has no form with the format does not keep the rest from losing it.
        is_on: has_some && (can_apply || !lacks_some),
        can_apply,
    }
}

/// The paragraph `own` with what of it is in `range` of the document to change.
fn restyle<'a>(own: &'a Own<'_>, range: ByteRange, format: Format) -> Restyle<'a> {
    let paragraph = own.paragraph();
    let selected = paragraph.characters(own.range(range));
    Restyle::new(paragraph, selected, format)
}

/// The paragraphs and headings with text in `range`.
fn words_in(split: &Split, range: ByteRange) -> impl Iterator<Item = usize> {
    let pieces = &split.pieces;
    let first = pieces.partition_point(|piece| piece.range.end <= range.start);
    let last = pieces.partition_point(|piece| piece.range.start < range.end);
    (first..last.max(first)).filter(move |&piece| {
        let (kind, content) = (pieces[piece].kind, pieces[piece].content);
        kind.has_words() && content.start < range.end && range.start < content.end
    })
}

/// What a command with `range` selected works on: that, or the word around the caret.
fn target(text: &str, split: &Split, range: ByteRange) -> Option<ByteRange> {
    if range.is_empty() {
        word_at(text, split, range.start)
    } else {
        Some(range)
    }
}

/// The word that has letters on both sides of `caret`.
fn word_at(text: &str, split: &Split, caret: u32) -> Option<ByteRange> {
    let around = ByteRange::new(caret.saturating_sub(1), caret + 1);
    let piece = words_in(split, around).next()?;
    let paragraph = Paragraph::of(text, split, piece);
    let at = paragraph.characters(ByteRange::new(caret, caret)).start;
    let word = word_in(&paragraph.reading, at)?;
    let shown = &paragraph.reading.shown[word];
    let start = paragraph.start + shown.first()?.range.start;
    let end = paragraph.start + shown.last()?.range.end;
    Some(ByteRange::new(start as u32, end as u32))
}

/// The characters of the word around a caret before character `at`, which has letters on both sides.
pub(super) fn word_in(reading: &Reading<'_>, at: usize) -> Option<Range<usize>> {
    let shown = &reading.shown;
    let is_letter = |at: usize| shown.get(at).is_some_and(is_word_part);
    // An apostrophe between letters is part of the word.
    let is_apostrophe = |at: usize| {
        let text = shown.get(at).map(|shown| shown.text.as_ref());
        matches!(text, Some("'" | "’")) && at > 0 && is_letter(at - 1) && is_letter(at + 1)
    };
    let is_part = |at: &usize| is_letter(*at) || is_apostrophe(*at);
    let first = (0..at).rev().take_while(is_part).last()?;
    let last = (at..shown.len()).take_while(is_part).last()?;
    Some(first..last + 1)
}

/// Whether the character is one that words are made of.
fn is_word_part(shown: &Shown<'_>) -> bool {
    let is_accent = |character: char| ('\u{300}'..='\u{36f}').contains(&character);
    let mut characters = shown.text.chars();
    characters.all(|character| character.is_alphanumeric() || is_accent(character))
        && !shown.text.is_empty()
}

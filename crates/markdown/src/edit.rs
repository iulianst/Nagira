//! What typing and deleting on the formatted page do to the Markdown. Its marks are hidden there, so
//! each edit has to leave them in a form that keeps the format of the text around it.
//!
//! A rule takes the text and a place, and gives one replacement of a byte range. It never exchanges
//! `*` and `_`, and adds no backslash but the one of a `|` in a table: see the fidelity rule in
//! `docs/round-trip-fidelity.md`.

mod alone;
mod beside;
mod between;
mod block;
mod cell;
mod code_line;
mod copy;
mod delete_between;
mod end_code;
mod enter;
mod fences;
mod format;
mod formula;
mod join;
mod levels;
mod link;
mod lists;
mod marks;
mod numbers;
mod paragraph;
mod rows;
mod shift;
mod shown;
mod signs;
mod state;
mod table;

use std::borrow::Cow;
use std::ops::Range;

use nagira_core::newline::{LineEnding, is_break};
use nagira_core::replacement::is_inside_crlf;
use nagira_core::{ByteRange, Replacement};

use crate::indent::{TAB, Walk};
use crate::pieces::{PIECE_BYTES, Piece, PieceKind, Split, line_end, line_start, trim_break};
use beside::{Ground, Made, Plan, has_formulas, keep_formulas, longer};
use end_code::insert_end;
use marks::code_marks;
use paragraph::{Paragraph, blank_lines};

pub use between::source_between;
pub use block::{BlockType, block_state, block_type, set_block, set_block_on_row};
pub use cell::CellSpot;
pub use copy::source;
pub use delete_between::delete_between;
pub use end_code::end_code;
pub use enter::{enter, hard_break, row_above, row_below};
pub use format::{Format, format_state, formats_at, has_word_at, set_format};
pub use formula::{FormulaSpot, Written, write_new};
pub use join::{backspace_at_start, delete_at_end};
pub use link::{LinkParts, link_at, set_link};
pub use lists::{indent, indent_item, leave_item, toggle_task, unindent, unindent_item};
pub use numbers::{can_continue, can_restart, continue_numbers, restart_numbers};
pub use rows::{backspace_on_row, delete_on_row, enter_on_row};
pub use shift::{Shifted, indent_between, unindent_between};
#[doc(hidden)]
pub use shown::{IMAGE, MarkKind, Marks, Reading, Shown, read};
pub use state::State;
pub use table::{ChangedTable, NEW_TABLE, TableEdit, change_table};

/// Where an edit is made.
#[derive(Clone, Copy, Debug)]
pub struct Spot<'a> {
    /// The document's text.
    pub text: &'a str,
    /// Its line ending, which new line breaks take.
    pub ending: LineEnding,
    /// Its pieces.
    pub split: &'a Split,
    /// The piece that is edited.
    pub piece: usize,
}

/// What a rule makes of an edit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Edited {
    /// The change to the text.
    pub made: Replacement,
    /// Where the caret is after it.
    pub caret: u32,
    /// What the next edit in the same place needs.
    pub kept: Kept,
}

/// What an edit leaves for the text typed next, until the caret moves.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Kept {
    /// The format of that text. Without it, the text takes the format of the character before it.
    pub formats: Option<Formats>,
    /// The spaces and line breaks that a deletion took with it, as they were. They go back around
    /// the text.
    pub before: String,
    /// As `before`, for after the text.
    pub after: String,
    /// Set when the first text of an item was deleted and Markdown has no place left for the text typed
    /// next: more of the item is right below and is its first block now, or the marker is on the line above.
    pub above: Option<Above>,
    /// Set when the caret is on a new line of indented code or HTML. Until it has text, that line is
    /// blank and in no block, but its text goes on with the block above.
    pub is_in_block: bool,
    /// The blank line that the edit put above an item because it has no text. It goes when the item gets
    /// text, or comes out of the item it is in.
    pub blank: Option<ByteRange>,
    /// Set when the edit does nothing but make an empty row between blocks.
    pub is_row: bool,
    /// Set when Enter split text and the spaces there went.
    pub gap: Option<Gap>,
    /// A formula that the edits made out of text starts here. It can be text again, if what is typed next needs that.
    pub new_formula: Option<u32>,
}

/// The spaces that went where text was split. They come back when it is joined again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Gap {
    /// Where the text after the split starts.
    pub at: u32,
    /// The spaces before the caret.
    pub before: String,
    /// The spaces after it.
    pub after: String,
}

impl Edited {
    /// The edit, which also deletes the blank line that `kept`, from the edit before it, has.
    #[must_use]
    pub fn without_blank(mut self, text: &str, kept: &Kept) -> Self {
        let range = self.made.range;
        let Some(blank) = kept.blank.filter(|blank| blank.end <= range.start) else {
            return self;
        };
        let between = &text[blank.end as usize..range.start as usize];
        self.made.text.insert_str(0, between);
        self.made.range = ByteRange::new(blank.start, range.end);
        self.caret -= blank.len();
        if let Some(above) = &mut self.kept.above {
            above.at -= blank.len();
        }
        self
    }
}

/// Where the first text of an item goes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Above {
    /// Where the text before it was.
    pub at: u32,
    /// What comes after the text, so that it does not join the block.
    pub end: String,
}

/// The marks of bold, italic and struck text, such as `**` or `__`, and whether text is inline code.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Formats {
    /// The marks of bold text.
    pub strong: Option<&'static str>,
    /// The marks of italic text.
    pub emphasis: Option<&'static str>,
    /// The marks of struck text.
    pub strikethrough: Option<&'static str>,
    /// Whether the text is inline code. Without it, the text is code only inside of code.
    pub code: Option<bool>,
}

impl Formats {
    fn from_marks([strong, emphasis, strikethrough]: [Option<&'static str>; 3]) -> Self {
        Self {
            strong,
            emphasis,
            strikethrough,
            code: None,
        }
    }

    fn marks(self) -> [Option<&'static str>; 3] {
        [self.strong, self.emphasis, self.strikethrough]
    }

    /// `text` with the marks around it, and around each paragraph if it has blank lines. Also where the text ends
    /// in that. `next` is what comes right after it.
    fn wrap(self, text: &str, next: &str) -> (String, usize) {
        let marks = self.marks();
        let open: String = marks.iter().flatten().copied().collect();
        let close: String = marks.iter().rev().flatten().copied().collect();
        let (mut out, mut end) = (String::new(), 0);
        let mut add = |paragraph: &str, blank: &str, next: &str| {
            let (open_code, close_code) = if self.code == Some(true) {
                code_marks(paragraph, 1)
            } else {
                Default::default()
            };
            let after = [&close_code, &close, blank, next].concat();
            out.extend([&open, &open_code, &*apart_from_sign(paragraph, &after)]);
            end = out.len();
            out.extend([&close_code, &close, blank]);
        };
        let mut rest = text;
        while let Some(blank) = blank_lines(rest) {
            add(&rest[..blank.start], &rest[blank.clone()], "");
            rest = &rest[blank.end..];
        }
        add(rest, "", next);
        (out, end)
    }
}

impl<'a> Spot<'a> {
    /// Makes an edit of the text of `pieces`, which are here, so that their formulas stay formulas. `gone` goes, and `typed`
    /// comes.
    fn keeping(
        self,
        pieces: Range<usize>,
        (gone, typed): (ByteRange, &str),
        kept: &Kept,
        rule: impl Fn(&Ground<'_>, Spot<'_>, ByteRange) -> Option<Edited>,
    ) -> Option<Edited> {
        let plan = Plan {
            pieces: self.with_beside(pieces),
            gone,
            linked: None,
            typed: &[typed],
            kept,
            made: Made::Always,
        };
        let shifted = keep_formulas(self.text, self.split, &plan, &|ground| {
            let edited = rule(ground, ground.spot(self), ground.range(gone))?;
            let range = ByteRange::new(edited.caret, edited.caret);
            Some(Shifted { edited, range })
        })?;
        Some(shifted.edited)
    }

    /// `pieces`, and the ones right above and below them that have a `$`: without a blank line between, an edit can make one
    /// block of two. Below, that can go on over blocks that would be text then.
    fn with_beside(self, pieces: Range<usize>) -> Range<usize> {
        let all = &self.split.pieces;
        let has_dollar = |piece: usize| {
            let Piece { kind, range, .. } = &all[piece];
            has_formulas(*kind) && self.text[range.start as usize..range.end as usize].contains('$')
        };
        let is_right_above = |piece: usize| {
            let above = self.at_piece(piece);
            let kind = above.piece().kind;
            let can_be_text = matches!(
                kind,
                PieceKind::Empty | PieceKind::Html | PieceKind::Source | PieceKind::Code(None)
            );
            let is_text = has_formulas(kind) || can_be_text;
            is_text && above.has_text_below(above.block_end())
        };
        let first = pieces.start.checked_sub(1);
        let first = first.filter(|&above| has_dollar(above) && is_right_above(above));
        let mut end = pieces.end;
        if !pieces.is_empty() {
            let start = all[pieces.end - 1].range.end;
            let is_near = |piece: &usize| all[*piece].range.end - start <= PIECE_BYTES as u32;
            let goes_on = |piece: &usize| {
                let can_go_on = || !self.at_piece(piece - 1).line_before_next().is_empty();
                is_right_above(piece - 1) && (*piece == pieces.end || is_near(piece) && can_go_on())
            };
            let below = pieces.end..all.len();
            let below = below.take_while(goes_on);
            end = below
                .filter(|piece| has_dollar(*piece))
                .last()
                .map_or(end, |last| last + 1);
        }
        first.unwrap_or(pieces.start)..end
    }

    /// The piece whose text or syntax the caret is in. `None` when it is in blank lines, which are in
    /// no block.
    #[must_use]
    pub fn find(text: &'a str, ending: LineEnding, split: &'a Split, caret: u32) -> Option<Self> {
        let starts = |piece: &Piece| piece.range.start <= caret;
        let piece = split.pieces.partition_point(starts).checked_sub(1)?;
        let spot = Self {
            text,
            ending,
            split,
            piece,
        };
        let caret = caret as usize;
        (spot.block_start() <= caret && caret <= spot.block_end()).then_some(spot)
    }

    /// What a line below the first text of the piece starts with.
    fn prefix_of_first(self) -> String {
        let Piece { kind, content, .. } = self.piece();
        if *kind == PieceKind::Empty {
            self.prefix_below(content.start as usize)
        } else {
            self.piece().prefix(self.text)
        }
    }

    /// What a line below the text starts with that gets written at byte `first`, where the piece has none. An item
    /// without text is as wide as its marker and one space, but with text all spaces there count, up to four.
    fn prefix_below(self, first: usize) -> String {
        let line = &self.text[line_start(self.text, first)..first];
        let is_marker = !is_blank(line);
        let columns = |end: usize| {
            let mut walk = Walk::new(line);
            walk.go_to(end);
            walk.column()
        };
        let gap = columns(line.len()) - columns(line.trim_end().len());
        let more = if is_marker && (1..=TAB).contains(&gap) {
            gap - 1
        } else {
            0
        };
        self.piece().prefix(self.text) + &" ".repeat(more)
    }

    fn piece(&self) -> &'a Piece {
        &self.split.pieces[self.piece]
    }
}

/// Puts `new` in place of `range`. A formula beside it stays one. `None` for a space that Markdown cannot hold.
#[must_use]
pub fn insert(at: Spot<'_>, range: ByteRange, new: &str, kept: &Kept) -> Option<Edited> {
    let edited = at.keeping(
        at.piece..at.piece + 1,
        (range, new),
        kept,
        |ground, at, range| insert_alone(at, range, &ground.typed(new), &ground.kept),
    )?;
    if !new.ends_with('\\') {
        return Some(edited);
    }
    // The text above can have something else in place of a `$`.
    Some(apart_from_next(at, edited))
}

/// As [`insert`], in a text whose formulas hold.
fn insert_alone(at: Spot<'_>, range: ByteRange, new: &str, kept: &Kept) -> Option<Edited> {
    let edited = insert_text(at, range, new, kept)?;
    // The blank line is for the first line of the item, not for text further down in it.
    let is_right_below = kept.blank.is_some_and(|blank| {
        let between = at
            .text
            .get(blank.end as usize..edited.made.range.start as usize);
        between.is_some_and(|between| !between.contains(['\r', '\n']))
    });
    Some(if is_right_below {
        edited.without_blank(at.text, kept)
    } else {
        edited
    })
}

fn insert_text(at: Spot<'_>, range: ByteRange, new: &str, kept: &Kept) -> Option<Edited> {
    let piece = at.piece();
    let has_break = new.contains(['\r', '\n']);
    if let Some(above) = kept.above.as_ref().filter(|_| range.is_empty()) {
        let prefix = at.prefix_below(above.at as usize);
        return insert_above(above, at.ending, &prefix, new, kept);
    }
    // The line right above a table is not there yet. It cannot start with a space.
    let is_above_table = piece.kind == PieceKind::Table && kept.after.contains(['\r', '\n']);
    if is_above_table && new.trim_matches(' ').is_empty() {
        return None;
    }
    if !is_in_words(piece, range) {
        let ended = insert_end(at, range, new, kept);
        return Some(ended.unwrap_or_else(|| insert_plain(at, range, new, kept)));
    }
    if piece.content.is_empty() {
        return insert_first(at, range.start, new, kept);
    }
    let paragraph = Paragraph::new(at);
    if has_break {
        let new = with_prefix(new, at.ending, &piece.prefix(at.text));
        let edited = paragraph.insert_lines(range, &new, kept);
        return Some(apart_from_below(at, edited));
    }
    paragraph.insert(range, new, kept)
}

/// `edited`, which put in text that ends with a `\`, with another one where that is within an escaped sign or a hard line
/// break of a text. The edit can make another block of what it was in, so the document is read again.
fn apart_from_next(at: Spot<'_>, mut edited: Edited) -> Edited {
    // Code has no escapes.
    let is_code = matches!(at.piece().kind, PieceKind::Code(_));
    if is_code || !is_in_new_escape(at, &edited) {
        return edited;
    }
    let Edited { made, caret, kept } = &mut edited;
    let behind = |at: u32| at + u32::from(at >= *caret);
    *kept = Kept {
        new_formula: kept.new_formula.map(behind),
        ..kept.moved(behind)
    };
    // Text at an end that was there before is not in the edit. The `\` can be that.
    let ByteRange { start, end } = made.range;
    if let Some(same) = at.text.get(*caret as usize..start as usize) {
        made.text.insert_str(0, same);
        made.range.start = *caret;
    }
    let place = (*caret - made.range.start) as usize;
    let same = place.saturating_sub(made.text.len());
    made.text
        .push_str(&at.text[end as usize..end as usize + same]);
    made.range.end += same as u32;
    made.text.insert(place, '\\');
    *caret += 1;
    edited
}

/// Whether `edited` leaves the caret within an escaped sign or a hard line break of a text.
fn is_in_new_escape(at: Spot<'_>, edited: &Edited) -> bool {
    let Some(text) = edited.made.apply(at.text) else {
        return false;
    };
    let caret = edited.caret as usize;
    let is_sign = |character: char| character.is_ascii_punctuation() || is_break(character);
    if !text
        .get(caret..)
        .is_some_and(|next| next.starts_with(is_sign))
    {
        return false;
    }
    if at.piece().kind == PieceKind::Cell {
        // It is text without its document, and stays a cell.
        let piece = longer(at.piece(), text.len());
        return Paragraph::from_source(&text, piece, &at.split.definitions).has_inside(caret);
    }
    let mut split = at.split.clone();
    split.update(&text, &edited.made);
    let holds = |piece: &Piece| {
        (piece.content.start as usize) < caret && caret < piece.content.end as usize
    };
    let piece = split.pieces.iter().position(holds);
    piece
        .filter(|&piece| split.pieces[piece].kind.has_words())
        .is_some_and(|piece| Paragraph::of(&text, &split, piece).has_inside(caret))
}

/// The edit that put lines in a block, with a blank line after them if the line below would go on with
/// the last one.
fn apart_from_below(at: Spot<'_>, edited: Edited) -> Edited {
    // Lines in any other block end where its text ended.
    let is_last_new = at.piece().kind == PieceKind::Empty || at.has_heading_marker();
    let blank = at.line_before_next();
    if blank.is_empty() || !is_last_new {
        return edited;
    }
    let (start, end) = (
        edited.made.range.start as usize,
        edited.made.range.end as usize,
    );
    // The edit can stop before the closing `#`s, or take in the line break after the block.
    let block_end = at.block_end();
    let last = end.max(block_end);
    let mut new = [&edited.made.text, &at.text[end..last]].concat();
    new.insert_str(new.len() - (last - block_end), &blank);
    let caret = edited.caret as usize - start;
    Edited {
        kept: edited.kept,
        ..at.changed(start..last, &new, caret)
    }
}

/// Deletes the characters shown in `range`, and whole units it touches. `kept` is what the edit before
/// left. The formulas beside them stay formulas.
#[must_use]
pub fn delete(at: Spot<'_>, range: ByteRange, kept: &Kept) -> Edited {
    let edited = at.keeping(
        at.piece..at.piece + 1,
        (range, ""),
        kept,
        |ground, at, range| Some(delete_alone(at, range, &ground.kept)),
    );
    edited.unwrap_or_else(|| delete_alone(at, range, kept))
}

/// As [`delete`], in a text whose formulas hold.
fn delete_alone(at: Spot<'_>, range: ByteRange, kept: &Kept) -> Edited {
    let piece = at.piece();
    if is_in_words(piece, range) && !range.is_empty() {
        let paragraph = Paragraph::new(at);
        let edited = paragraph.delete(range, kept);
        return if paragraph.is_all_in(range) {
            emptied(at, edited)
        } else {
            edited
        };
    }
    if range.is_empty() {
        return Edited::moved(range.start as usize);
    }
    let range = without_prefixes(at, range);
    // A line of a paragraph that is shown as source needs no prefix.
    if !at.is_plain() || piece.kind == PieceKind::Source || range.start < piece.content.start {
        return edited(range, String::new(), Kept::default());
    }
    at.write_code(range, "", "")
}

/// The deletion of all the text of a paragraph or heading, with what its item needs then.
fn emptied(at: Spot<'_>, edited: Edited) -> Edited {
    let line = at.line_above_empty();
    let mut edited = if line.is_empty() {
        edited
    } else {
        let (start, made) = (at.block_start(), &edited.made);
        let own = &at.text[start..made.range.start as usize];
        let new = [&line, own, &made.text].concat();
        let caret = line.len() + edited.caret as usize - start;
        let blank = ByteRange::new(start as u32, (start + line.len()) as u32);
        Edited {
            kept: Kept {
                blank: Some(blank),
                ..edited.kept
            },
            ..at.changed(start..made.range.end as usize, &new, caret)
        }
    };
    let gap = at.gap_in_item();
    if !gap.is_empty() {
        let end = at.text[gap.clone()].to_owned();
        let mut edited = without_gap(at, edited, gap);
        let at = edited.caret;
        edited.kept.above = Some(Above { at, end });
        return edited;
    }
    let is_above = at.is_above_block();
    if is_above || at.is_below_marker() {
        let is_heading = matches!(at.piece().kind, PieceKind::Heading(_));
        let levels = at.piece().levels.len();
        // The underline kept the text of a heading apart from the block.
        let end = if is_heading && is_above && at.has_text_below(at.block_end()) {
            at.blank_line(levels)
        } else {
            String::new()
        };
        edited.kept.above = Some(Above {
            at: edited.caret,
            end,
        });
    }
    edited
}

/// The edit, which also deletes the blank lines in `gap`, at the end of the piece.
fn without_gap(at: Spot<'_>, edited: Edited, gap: Range<usize>) -> Edited {
    let (made, end) = (&edited.made, at.piece().range.end as usize);
    let start = made.range.start as usize;
    let mut new = [&made.text, &at.text[made.range.end as usize..end]].concat();
    let after = new.len() - (end - gap.end);
    new.replace_range(after - gap.len()..after, "");
    let caret = edited.caret as usize - start;
    Edited {
        kept: edited.kept,
        ..at.changed(start..end, &new, caret)
    }
}

/// `range` in code, HTML or source, without the prefixes of the lines that it starts and ends on.
fn without_prefixes(at: Spot<'_>, range: ByteRange) -> ByteRange {
    let (start, end) = (range.start as usize, range.end as usize);
    if at.needs_line(&(start..end)) {
        // The line there is not in the code.
        return range;
    }
    let start = at.after_prefix(start);
    let end = at.after_prefix(end).max(start);
    ByteRange::new(start as u32, end as u32)
}

/// Puts `new` where the caret is in blank lines or after the last block, so in no piece. Adds a blank
/// line on a side where the text would join what is there, but not under a hard line break. `None` for
/// a space.
#[must_use]
pub fn insert_on_row(
    text: &str,
    ending: LineEnding,
    split: &Split,
    caret: u32,
    new: &str,
    kept: &Kept,
) -> Option<Edited> {
    let is_space = new.trim_matches(' ').is_empty();
    if is_space && !kept.is_in_block {
        return None;
    }
    let at = caret as usize;
    let line = line_start(text, at);
    let is_row = is_blank(&text[line..at]);
    let prefix = if is_row { &text[line..at] } else { "" };
    if let Some(above) = &kept.above {
        return insert_above(above, ending, prefix, new, kept);
    }
    if kept.is_in_block {
        let new = with_prefix(new, ending, prefix);
        let kept = Kept {
            is_in_block: is_space,
            ..Kept::default()
        };
        return Some(Edited {
            caret: caret + new.len() as u32,
            ..edited(ByteRange::new(caret, caret), new, kept)
        });
    }
    // Two spaces at the end of a line are a hard line break only in a paragraph.
    let starts = |piece: &Piece| (piece.range.start as usize) < line;
    let block = split.pieces.partition_point(starts).checked_sub(1);
    let is_text = block.is_some_and(|block| split.pieces[block].kind == PieceKind::Paragraph);
    let above = &text[..line];
    let above = &above[line_start(above, trim_break(above, line))..];
    let joins_above = !is_row || !(is_blank(above) || is_text && ends_in_hard_break(above));
    let below = &text[line_end(text, at)..];
    let below = &below[..line_end(below, 0)];
    let mut start = String::new();
    if !is_row {
        start.push_str(ending.as_str());
    }
    if joins_above {
        start.push_str(ending.as_str());
        start.push_str(prefix);
    }
    let new = with_prefix(new, ending, prefix);
    let formats = kept.formats.unwrap_or_default();
    let (written, end) = formats.wrap(&new, "");
    let caret = caret + (start.len() + end) as u32;
    start.push_str(&written);
    if is_row && !is_blank(below) {
        start.push_str(ending.as_str());
        start.push_str(prefix.trim_end());
    }
    Some(Edited {
        caret,
        ..edited(ByteRange::new(at as u32, at as u32), start, typed(formats))
    })
}

/// Whether an edit of `range` is in the words of a paragraph or heading.
fn is_in_words(piece: &Piece, range: ByteRange) -> bool {
    let words = piece.kind.has_words() || piece.kind == PieceKind::Empty;
    words && piece.content.start <= range.start && range.end <= piece.content.end
}

/// Puts text in the document as it is. A line break takes the prefix of the containers with it.
/// A line of code that lacks a part of its prefix gets it.
fn insert_plain(at: Spot<'_>, range: ByteRange, new: &str, kept: &Kept) -> Edited {
    let removed = without_prefixes(at, range);
    if at.is_plain() && at.piece().content.start <= removed.start {
        return at.write_code(removed, &[&kept.before, new].concat(), &kept.after);
    }
    let new = with_prefix(new, at.ending, &at.prefix_of_first());
    let start = [&kept.before, new.as_str()].concat();
    Edited {
        caret: removed.start + start.len() as u32,
        ..edited(removed, start + &kept.after, Kept::default())
    }
}

/// Writes the first text of an item where the one before it was.
fn insert_above(
    above: &Above,
    ending: LineEnding,
    prefix: &str,
    new: &str,
    kept: &Kept,
) -> Option<Edited> {
    if new.trim_matches(' ').is_empty() {
        return None;
    }
    let formats = kept.formats.unwrap_or_default();
    let new = with_prefix(new, ending, prefix);
    let (written, end) = formats.wrap(&new, &above.end);
    Some(Edited {
        caret: above.at + end as u32,
        ..edited(
            ByteRange::new(above.at, above.at),
            written + &above.end,
            typed(formats),
        )
    })
}

/// Writes the first text of a heading or item. A space completes a marker that has none.
fn insert_first(at: Spot<'_>, caret: u32, new: &str, kept: &Kept) -> Option<Edited> {
    let range = ByteRange::new(caret, caret);
    let (before, next) = at.text.split_at(caret as usize);
    let is_space = new.trim_matches(' ').is_empty();
    if is_space && (before.is_empty() || before.ends_with([' ', '\t', '\r', '\n'])) {
        return None;
    }
    if is_space || new.contains(['\r', '\n']) {
        let mut edited = insert_plain(at, range, &apart_from_sign(new, next), kept);
        if !is_space {
            edited.made.text.push_str(&at.line_before_next());
        }
        return Some(edited);
    }
    let formats = kept.formats.unwrap_or_default();
    let (written, end) = formats.wrap(new, next);
    Some(Edited {
        caret: caret + end as u32,
        ..edited(range, written + &at.line_before_text(), typed(formats))
    })
}

/// What typing leaves: the next text has the same format.
fn typed(formats: Formats) -> Kept {
    Kept {
        formats: Some(formats),
        ..Kept::default()
    }
}

/// The edit that puts `text` in `range`, with the caret at the start.
fn edited(range: ByteRange, text: String, kept: Kept) -> Edited {
    Edited {
        caret: range.start,
        made: Replacement { range, text },
        kept,
    }
}

/// The change from `old`, which starts at byte `start` of the document, to `new`: from the first
/// character that differs to the last. The caret is at `caret` in `new`, or after the line break there.
fn changed(old: &str, start: usize, new: &str, caret: usize) -> Edited {
    let same = |a: &str, b: &str| -> usize {
        let pairs = a.chars().zip(b.chars()).take_while(|(a, b)| a == b);
        pairs.map(|(a, _)| a.len_utf8()).sum()
    };
    let mut before = same(old, new);
    // The two bytes of a CRLF change together.
    if is_inside_crlf(old, before) || is_inside_crlf(new, before) {
        before -= 1;
    }
    let pairs = old[before..].chars().rev().zip(new[before..].chars().rev());
    let mut after: usize = pairs
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    if old[old.len() - after..].starts_with('\n') {
        after -= 1;
    }
    let range = ByteRange::new((start + before) as u32, (start + old.len() - after) as u32);
    let caret = caret + usize::from(is_inside_crlf(new, caret));
    Edited {
        caret: (start + caret) as u32,
        ..edited(
            range,
            new[before..new.len() - after].to_owned(),
            Kept::default(),
        )
    }
}

/// `text` with each line break written as `ending` and `prefix`. A blank line gets no spaces at its
/// end.
fn with_prefix(text: &str, ending: LineEnding, prefix: &str) -> String {
    let text = nagira_core::newline::normalize(text, LineEnding::Lf);
    let mut lines = text.split('\n');
    let mut out = lines.next().unwrap_or_default().to_owned();
    let count = text.matches('\n').count();
    for (index, line) in lines.enumerate() {
        out.push_str(ending.as_str());
        let blank = line.is_empty() && index + 1 < count;
        out.push_str(if blank { prefix.trim_end() } else { prefix });
        out.push_str(line);
    }
    out
}

/// `text`, with another `\` where it ends with one that would escape the sign that `next`, right after it, starts
/// with. A tick there ends inline code, which has no escapes.
fn apart_from_sign<'a>(text: &'a str, next: &str) -> Cow<'a, str> {
    let backslashes = text.len() - text.trim_end_matches('\\').len();
    let is_sign = |character: char| character.is_ascii_punctuation() && character != '`';
    if backslashes % 2 == 1 && next.starts_with(is_sign) {
        [text, "\\"].concat().into()
    } else {
        text.into()
    }
}

/// Adds `part` to `text`. Two line breaks that meet stay two, as in `Replacement::apart`.
fn push_apart(text: &mut String, part: &str) {
    if text.ends_with('\r') && part.starts_with('\n') {
        text.push('\n');
    }
    text.push_str(part);
}

/// Whether `line` has only spaces and quote markers.
fn is_blank(line: &str) -> bool {
    line.trim_matches([' ', '\t', '>', '\r', '\n']).is_empty()
}

fn ends_in_hard_break(line: &str) -> bool {
    let line = &line[..trim_break(line, line.len())];
    line.ends_with("  ") || line.ends_with('\\')
}

#[cfg(test)]
mod tests;

//! The block or cell around a formula, and how it reads with one form of the formula or another in it.

use std::ops::Range;

use nagira_core::ByteRange;
use rune_markdown::{Event, Parser};

use super::Form;
use crate::edit::Spot;
use crate::inline::{InlineKind, InlineRange, inlines_with_math};
use crate::math::is_escaped;
use crate::pieces::{
    Definitions, Level, PIECE_BYTES, Piece, PieceKind, Place, Split, line_end, line_start, split,
};
use crate::{front_matter, options};

/// What stands for a formula that is not there yet, in the reading that all others are compared with. The commas are
/// signs as `$` is, so marks beside them read as beside a formula. The space keeps them from being an address, in which
/// no formula is. With them, a `$` before the place and one after it can be a formula, which a real one keeps apart: then
/// a formula stands for it.
pub(super) const STAND_INS: [&str; 3] = [", ,", "$`x`$", "$x$"];

/// The place of a formula in the document.
#[derive(Clone, Debug)]
pub(in crate::edit) struct Around<'a> {
    pub at: Spot<'a>,
    /// The formula with its signs, or what is in its place.
    pub place: Range<usize>,
}

/// The lines of the block with a hole for the formula. They are read alone, since the document can be long.
pub(super) struct Lines<'a> {
    around: &'a Around<'a>,
    before: String,
    after: String,
    /// How they read with what all forms are compared with.
    plain: Reading,
}

/// How the lines read, but for the hole. All places are as if that had no length.
#[derive(Debug, PartialEq)]
struct Reading {
    pieces: Vec<Piece>,
    /// The piece with the hole.
    own: usize,
    definitions: Definitions,
    inlines: Vec<InlineRange>,
}

/// The TeX and the range of a formula that was read.
type Found = (InlineKind, ByteRange);

impl<'a> Around<'a> {
    /// What a line starts with that is written below the one with the start of the formula.
    pub fn prefix(&self) -> String {
        let (text, piece) = (self.at.text, self.at.piece());
        let line = line_start(text, self.place.start);
        if line <= piece.content.start as usize {
            return piece.prefix(text);
        }
        text[line..line + piece.line_prefix(text, line)].to_owned()
    }

    /// The lines that tell what a form of the formula reads as. `None` where no formula can be.
    pub(super) fn lines(&'a self) -> Option<Lines<'a>> {
        let (text, piece) = (self.at.text, self.at.piece());
        if !piece.kind.has_words() {
            return None;
        }
        let (before, after) = self.own_lines().unwrap_or_else(|| {
            let (before, after) = (&text[..self.place.start], &text[self.place.end..]);
            (before.to_owned(), after.to_owned())
        });
        Lines::new(self, before, after)
    }

    /// Whether the formula there is `form`, and all else reads as without it.
    pub fn has(&self, form: &Form) -> bool {
        self.lines().is_some_and(|lines| lines.have(form))
    }

    /// The lines of the block before and after the place. `None` if they have to be read with the whole document.
    pub(super) fn own_lines(&self) -> Option<(String, String)> {
        let text = self.at.text;
        if self.at.piece().kind == PieceKind::Cell {
            return None;
        }
        let first = self.first_block();
        // The line below shows whether it still ends the block. Its start is enough, since it can be as long as the
        // document. But one like the second row of a table makes one by how many columns all of it has.
        let next = line_end(text, self.at.block_end());
        let mut end = line_end(text, next).min(text.floor_char_boundary(next + PIECE_BYTES));
        if is_like_second_row(&text[next..end]) {
            end = line_end(text, next);
        }
        let before = above(first) + &text[first.block_start()..self.place.start];
        let after = text[self.place.end..end].to_owned();
        self.is_as_in_the_document(&before, &after)
            .then_some((before, after))
    }

    /// Whether the block is the same between `before` and `after` as in the document. That says nothing of the formula:
    /// where none can be, the whole document has no place for one either.
    fn is_as_in_the_document(&self, before: &str, after: &str) -> bool {
        let now = &self.at.text[self.place.clone()];
        let pieces = split(&[before, now, after].concat()).pieces;
        let starts = |piece: &Piece| piece.range.start as usize <= before.len();
        let Some(own) = pieces.partition_point(starts).checked_sub(1) else {
            return false;
        };
        let (here, there) = (&pieces[own], self.at.piece());
        let start = here.content.start as usize + self.place.start;
        let is_same = |(here, there): (&Level, &Level)| match (here, there) {
            (Level::Quote, Level::Quote) => true,
            (Level::Item(here), Level::Item(there)) => {
                let is_same_box = !there.starts || here.task == there.task;
                here.width == there.width && here.starts == there.starts && is_same_box
            }
            _ => false,
        };
        here.kind == there.kind
            && start == there.content.start as usize + before.len()
            && here.levels.len() == there.levels.len()
            && here.levels.iter().zip(&there.levels).all(is_same)
    }

    /// The block with the formula, or the definitions right above it: the next line can be the title of one.
    fn first_block(&self) -> Spot<'a> {
        let above = self.at.piece.checked_sub(1);
        let above = above.map(|above| self.at.at_piece(above));
        let is_source = |above: &Spot<'_>| above.piece().kind == PieceKind::Source;
        match above.filter(is_source) {
            Some(above) if !self.at.is_apart() => above,
            _ => self.at,
        }
    }
}

/// Whether `line` has nothing but quote marks and what the second row of a table has. `- |` is one, and an item too.
fn is_like_second_row(line: &str) -> bool {
    line.split('|').all(|cell| {
        let dashes = cell.trim_matches([' ', '\t', '>']);
        dashes.trim_matches(['-', ':']).is_empty()
    })
}

/// Lines that open the quotes and items that the piece `at` goes on in. They have the width that these have in the document.
/// Right below a definition, a line can be text that is code or HTML elsewhere, so one is there too. That has a title, or a
/// first line in quotes would be it.
pub(in crate::edit) fn above(at: Spot<'_>) -> String {
    let is_open = |level: &&Level| !matches!(level, Level::Item(item) if item.starts);
    let (mut marks, mut blank) = (String::new(), String::new());
    for level in at.piece().levels.iter().take_while(is_open) {
        match level {
            Level::Quote => {
                marks.push_str("> ");
                blank.push_str("> ");
            }
            Level::Item(item) => {
                marks.push_str(&marker(item.width));
                blank.push_str(&" ".repeat(item.width));
            }
        }
    }
    let start = if marks.is_empty() {
        "\n".to_owned()
    } else {
        [&marks, "x\n", blank.trim_end(), "\n"].concat()
    };
    let before = at.piece.checked_sub(1).map(|before| at.at_piece(before));
    let is_definition = |before: Spot<'_>| before.piece().kind == PieceKind::Source;
    if before.is_some_and(is_definition) && !at.is_apart() {
        start + &blank + "[x]: x \"x\"\n"
    } else {
        start
    }
}

/// A marker of an item whose text starts after `width` columns. More than four spaces after it would be code, so a wide
/// one has a long number.
fn marker(width: usize) -> String {
    const LONGEST: usize = "123456789. ".len();
    match width {
        0..=2 => "- ".to_owned(),
        3..=LONGEST => format!("{}. ", &"123456789"[..width - 2]),
        _ => format!("{:<width$}", "123456789."),
    }
}

impl<'a> Lines<'a> {
    fn new(around: &'a Around<'a>, before: String, after: String) -> Option<Self> {
        let read = |new: &str| Reading::of(around, [&before, new, &after]);
        // All has to stay as it is with the formula that is there.
        let now = read(&around.at.text[around.place.clone()]).filter(|(_, found)| found.is_some());
        let (plain, _) = now.or_else(|| STAND_INS.into_iter().find_map(read))?;
        Some(Self {
            around,
            before,
            after,
            plain,
        })
    }

    /// Whether the block has the formula `form` in the hole, and all else is as before.
    pub fn have(&self, form: &Form) -> bool {
        let reading = Reading::of(self.around, [&self.before, &form.source, &self.after]);
        let Some((reading, Some((InlineKind::Math { tex, signs }, range)))) = reading else {
            return false;
        };
        let start = self.before.len();
        let is_whole = usize_range(range) == (start..start + form.source.len());
        is_whole
            && signs == form.signs
            && without_indents(&tex) == without_indents(&form.tex.text().replace('\0', "\u{fffd}"))
            && reading == self.plain
            && !self.makes_front_matter(form)
    }

    /// Whether `form` makes front matter of all above it. The lines that are read do not show that.
    fn makes_front_matter(&self, form: &Form) -> bool {
        let Around { at, place } = self.around;
        let is_open = |text: &str| text.starts_with("---") || text.starts_with("+++");
        let is_cell = at.piece().kind == PieceKind::Cell;
        if is_cell || !is_open(at.text) || front_matter(at.text).is_some() {
            return false;
        }
        let text = [&at.text[..place.start], &form.source, &at.text[place.end..]].concat();
        front_matter(&text).is_some()
    }

    /// How many backticks in a row the block has outside of the hole.
    pub fn ticks(&self) -> Vec<usize> {
        [ticks_in(&self.before), ticks_in(&self.after)].concat()
    }
}

/// The lengths of the rows of backticks in `text`. One after a `\` is text.
fn ticks_in(text: &str) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find('`') {
        let start = at + found;
        let end = text.len() - text[start..].trim_start_matches('`').len();
        rows.push(end - start - usize::from(is_escaped(text, start)));
        at = end;
    }
    rows
}

/// `tex` without the spaces at the start of its later lines, which Markdown leaves out.
pub(super) fn without_indents(tex: &str) -> String {
    let mut lines = tex.split('\n');
    let mut out = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        out.push('\n');
        out.push_str(line.trim_start_matches([' ', '\t']));
    }
    out
}

impl Reading {
    /// How the three parts of a text read, the second of which is in the hole. Also the formula that is there. `None` if
    /// the hole is not in text.
    fn of(around: &Around<'_>, parts: [&str; 3]) -> Option<(Self, Option<Found>)> {
        let text = parts.concat();
        let start = parts[0].len();
        let hole = start..start + parts[1].len();
        let Spot {
            split: known,
            piece,
            ..
        } = around.at;
        let (mut pieces, mut own, definitions) = if around.at.piece().kind == PieceKind::Cell {
            if text.contains(['\r', '\n']) {
                return None;
            }
            let mut cell = known.pieces[piece].clone();
            let whole = ByteRange::new(0, text.len() as u32);
            (cell.range, cell.content) = (whole, whole);
            (vec![cell], 0, Definitions::default())
        } else {
            let Split {
                pieces,
                definitions,
                ..
            } = split(&text);
            let starts = |piece: &Piece| piece.range.start as usize <= hole.start;
            let own = pieces.partition_point(starts).checked_sub(1)?;
            (pieces, own, definitions)
        };
        join_long(&text, &hole, &mut pieces, &mut own);
        let content = usize_range(pieces[own].content);
        if !pieces[own].kind.has_words() || hole.start < content.start || content.end < hole.end {
            return None;
        }
        let inlines = inlines_with_math(&text, &pieces[own], &known.definitions);
        // The inlines say where the text ends.
        pieces[own].content.end = pieces[own].range.end;
        for piece in &mut pieces {
            piece.range = without(&hole, piece.range)?;
            piece.content = without(&hole, piece.content)?;
        }
        let (inlines, found) = outside(&hole, inlines)?;
        let reading = Self {
            pieces,
            own,
            definitions,
            inlines,
        };
        Some((reading, found))
    }
}

/// Makes one paragraph of the piece `own` with the hole and the others of its block, if that is one only too long to be
/// edited. The formula has its signs then as before. Definitions are such pieces too.
fn join_long(text: &str, hole: &Range<usize>, pieces: &mut Vec<Piece>, own: &mut usize) {
    if pieces[*own].kind != PieceKind::Source {
        return;
    }
    let is_first = |piece: &Piece| matches!(piece.place, Place::Only | Place::First);
    let is_last = |piece: &Piece| matches!(piece.place, Place::Only | Place::Last);
    let first = pieces[..=*own].iter().rposition(is_first).unwrap_or(*own);
    let last = pieces[*own..].iter().position(is_last);
    let last = last.map_or(*own, |last| *own + last);
    let (start, end) = (pieces[first].content.start, pieces[last].content.end);
    if ((end - start) as usize) <= PIECE_BYTES || !has_events(text, hole) {
        return;
    }
    let range = ByteRange::new(pieces[first].range.start, pieces[last].range.end);
    pieces.drain(first + 1..=last);
    let whole = &mut pieces[first];
    (whole.kind, whole.place) = (PieceKind::Paragraph, Place::Only);
    (whole.range, whole.content) = (range, ByteRange::new(start, end));
    *own = first;
}

/// Whether the parser finds something in the hole, as it does in a paragraph and not in a definition.
fn has_events(text: &str, hole: &Range<usize>) -> bool {
    let body = front_matter(text).map_or(0, |(_, body)| body);
    let mut events = Parser::new_ext(&text[body..], options()).into_offset_iter();
    events.any(|(event, range)| {
        let is_block = matches!(event, Event::Start(_) | Event::End(_));
        !is_block && range.start + body < hole.end && hole.start < range.end + body
    })
}

/// Where `range` is without the hole. `None` if it ends inside of that.
fn without(hole: &Range<usize>, range: ByteRange) -> Option<ByteRange> {
    let place = |at: u32| match at as usize {
        at if at <= hole.start => Some(at as u32),
        at if at >= hole.end => Some((at - hole.len()) as u32),
        _ => None,
    };
    Some(ByteRange::new(place(range.start)?, place(range.end)?))
}

/// The `inlines` that are not in the hole, and the formula that is all of it. `None` if the hole is in something else than
/// text and what goes around text.
fn outside(
    hole: &Range<usize>,
    inlines: Vec<InlineRange>,
) -> Option<(Vec<InlineRange>, Option<Found>)> {
    let mut out = Vec::with_capacity(inlines.len());
    let mut found = None;
    for InlineRange { range, mut kind } in inlines {
        let Range { start, end } = usize_range(range);
        let is_apart = end <= hole.start || hole.end <= start;
        match &mut kind {
            InlineKind::Math { .. } if (start..end) == *hole => {
                found = Some((kind, range));
                continue;
            }
            InlineKind::Text => {
                let parts = [start..end.min(hole.start), start.max(hole.end)..end];
                for part in parts.into_iter().filter(|part| part.start < part.end) {
                    let part = ByteRange::new(part.start as u32, part.end as u32);
                    push_text(&mut out, without(hole, part)?);
                }
                continue;
            }
            InlineKind::Code { content } if is_apart => *content = without(hole, *content)?,
            InlineKind::Emphasis
            | InlineKind::Strong
            | InlineKind::Strikethrough
            | InlineKind::Link { .. } => {}
            _ if is_apart => {}
            _ => return None,
        }
        let range = without(hole, range)?;
        out.push(InlineRange { range, kind });
    }
    Some((out, found))
}

/// Adds text at `range` to `inlines`. It is one with the text right before it.
fn push_text(inlines: &mut Vec<InlineRange>, range: ByteRange) {
    match inlines.last_mut() {
        Some(last) if last.kind == InlineKind::Text && last.range.end == range.start => {
            last.range.end = range.end;
        }
        _ => inlines.push(InlineRange {
            range,
            kind: InlineKind::Text,
        }),
    }
}

fn usize_range(range: ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}

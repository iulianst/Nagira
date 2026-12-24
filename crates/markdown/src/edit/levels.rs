//! The quotes and items around text, and how lines are written when those change.

use std::ops::Range;

use super::enter::heading_start;
use super::{Edited, Spot, changed, is_blank};
use crate::indent::{TAB, Walk};
use crate::pieces::{Item, Level, Piece, PieceKind, line_end, line_start, split, trim_break};

/// A change of the levels around a piece: `drop` of them, from the one at `at`, go. The line that an
/// item starts on gets `first` in their place, and the other lines get `rest`.
#[derive(Clone, Debug, Default)]
pub(super) struct Relevel {
    pub at: usize,
    pub drop: usize,
    pub first: String,
    pub rest: String,
}

/// The marker of an item, such as `- ` or `10. `.
#[derive(Clone, Debug)]
pub(super) struct Marker<'a> {
    /// The columns before it.
    indent: usize,
    /// Its number, as it is written.
    number: Option<u64>,
    /// The bullet, or what follows the number.
    sign: &'a str,
    /// The columns after it.
    gap: usize,
}

impl Marker<'_> {
    pub fn write(&self) -> String {
        let number = self
            .number
            .map_or(String::new(), |number| number.to_string());
        let (indent, gap) = (" ".repeat(self.indent), " ".repeat(self.gap));
        format!("{indent}{number}{}{gap}", self.sign)
    }

    /// The columns up to the text of the item.
    pub fn width(&self) -> usize {
        self.write().len()
    }

    /// The marker right after another one on the same line. Spaces before it would be the gap of that one,
    /// so they come after it, unless that would make code of the text or `is_code` is set.
    pub fn after_marker(mut self, is_code: bool) -> Self {
        if !is_code && self.indent + self.gap <= TAB {
            self.gap += self.indent;
        }
        self.indent = 0;
        self
    }

    /// The marker of the first item of a list inside another.
    pub fn first(mut self) -> Self {
        self.indent = 0;
        self.number = self.number.map(|_| 1);
        self
    }

    /// The marker of the item `count` places further down in its list.
    pub fn further(mut self, count: u64) -> Self {
        // Markdown reads up to nine digits.
        self.number = self.number.map(|number| (number + count).min(999_999_999));
        self
    }
}

impl<'a> Spot<'a> {
    pub(super) fn at_piece(self, piece: usize) -> Self {
        Self { piece, ..self }
    }

    /// Where the first line of the piece that is not blank starts. Its items start on it. The first line of
    /// code is in the piece also when it looks blank, and that of a quote without text, which has only `>`.
    #[must_use]
    pub fn block_start(self) -> usize {
        let Piece { range, content, .. } = self.piece();
        let mut line = range.start as usize;
        while line < range.end as usize {
            let end = line_end(self.text, line);
            let has_content = !content.is_empty() && end > content.start as usize;
            if has_content || !is_blank(&self.text[line..end]) {
                return line;
            }
            line = end;
        }
        let start = range.start as usize;
        let sign = self.text[start..range.end as usize].find('>');
        sign.map_or(start, |sign| line_start(self.text, start + sign))
    }

    /// Where the last line of the piece that is not blank ends, without its line break.
    #[must_use]
    pub fn block_end(self) -> usize {
        let range = self.piece().range;
        let mut content = self.piece().content.end as usize;
        if self.has_no_line() {
            content = trim_break(self.text, content);
        }
        let mut end = range.end as usize;
        while end > content {
            let line = line_start(self.text, trim_break(self.text, end));
            if !is_blank(&self.text[line..end]) {
                break;
            }
            end = line;
        }
        trim_break(self.text, end).max(content)
    }

    /// Whether the text above the piece is a blank line, or there is none.
    pub(super) fn is_apart(self) -> bool {
        let start = self.block_start();
        let above = line_start(self.text, trim_break(self.text, start));
        start == 0 || is_blank(&self.text[above..start])
    }

    /// Whether the piece is right under a paragraph, or something that could go on like one.
    pub(super) fn is_below_text(self) -> bool {
        let above = self.piece.checked_sub(1).map(|above| self.at_piece(above));
        above.is_some_and(|above| {
            !matches!(
                above.piece().kind,
                PieceKind::Heading(_) | PieceKind::Rule | PieceKind::Code(_) | PieceKind::Empty
            )
        }) && !self.is_apart()
    }

    /// Whether the line after byte `end`, the end of a line, has something on it.
    pub(super) fn has_text_below(self, end: usize) -> bool {
        let next = line_end(self.text, end);
        !is_blank(&self.text[next..line_end(self.text, next)])
    }

    /// A line break and what an empty line has in the first `levels` levels of the piece.
    pub(super) fn blank_line(self, levels: usize) -> String {
        let prefix = self.piece().level_prefix(self.text, levels);
        [self.ending.as_str(), prefix.trim_end()].concat()
    }

    /// A blank line to put above the piece, where only the first `levels` levels are.
    pub(super) fn line_above(self, levels: usize) -> String {
        let line = self.blank_line(levels);
        [&line[self.ending.as_str().len()..], self.ending.as_str()].concat()
    }

    /// The blank line that the item starting in the piece needs above it when it has no text: `-` right
    /// under text makes a heading of it. Empty if it needs none.
    pub(super) fn line_above_empty(self) -> String {
        match self.item() {
            Some((level, item)) if item.starts => {
                let is_first = self.item_before(level).is_none();
                let is_inside = (0..level).any(|level| starts(self.piece(), level));
                if is_first && !is_inside && self.is_below_text() {
                    self.line_above(level)
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        }
    }

    /// The blank line that text in an empty item or quote needs below it, where the line right below would
    /// go on with that text. Empty if it needs none.
    pub(super) fn line_before_text(self) -> String {
        if self.piece().kind == PieceKind::Empty {
            self.line_before_next()
        } else {
            String::new()
        }
    }

    /// The blank line that a line of plain text at the end of the piece, or in place of it, needs below it.
    /// Empty if it needs none.
    pub(super) fn line_before_next(self) -> String {
        let below = self.split.pieces.get(self.piece + 1);
        let Some(below) = below.filter(|_| self.has_text_below(self.block_end())) else {
            return String::new();
        };
        let next = self.at_piece(self.piece + 1);
        let marked = (0..below.levels.len()).find(|&level| starts(below, level));
        let is_apart = match (marked, below.kind) {
            // The next item of a list always ends the text, but a list in it or after a quote may not.
            (Some(level), _) => {
                matches!(self.piece().levels.get(level), Some(Level::Item(_)))
                    || !next.runs_on_at(level)
            }
            // `---` right below text makes a heading of it.
            (_, PieceKind::Rule) => !self.text[below.content.start as usize..].starts_with('-'),
            (_, PieceKind::Code(Some(_)) | PieceKind::Empty) => true,
            (_, PieceKind::Heading(_)) => next.has_heading_marker(),
            _ => below.has_marker(),
        };
        if is_apart {
            return String::new();
        }
        self.blank_line(below.levels.len().min(self.piece().levels.len()))
    }

    /// Whether an item starts in the piece and would start with the block below it, if the piece had no
    /// text. A `#` heading stays without text.
    pub(super) fn is_above_block(self) -> bool {
        let levels = 0..self.piece().levels.len();
        let Some(level) = levels.rev().find(|&level| starts(self.piece(), level)) else {
            return false;
        };
        // A blank line below a marker ends the item, but not if the item starts with a quote.
        let is_quoted = self.piece().levels[level..].contains(&Level::Quote);
        !self.has_heading_marker()
            && self.item_pieces(level).end > self.piece + 1
            && (self.has_text_below(self.block_end()) || is_quoted)
    }

    /// The blank lines between an item without text and more of it: below a bare marker they would end the
    /// item. Empty if there are none.
    pub(super) fn gap_in_item(self) -> Range<usize> {
        let end = self.block_end();
        let levels = 0..self.piece().levels.len();
        let level = levels.rev().find(|&level| starts(self.piece(), level));
        let is_ended = level.is_some_and(|level| {
            let is_quoted = self.piece().levels[level..].contains(&Level::Quote);
            !is_quoted && self.item_pieces(level).end > self.piece + 1
        });
        if !is_ended || self.has_heading_marker() || self.has_text_below(end) {
            return end..end;
        }
        end..trim_break(self.text, self.piece().range.end as usize).max(end)
    }

    /// Whether the first line of the piece is right below text and would go on with that text, if it was
    /// not in an item at `level`.
    pub(super) fn runs_on_at(self, level: usize) -> bool {
        let start = self.block_start();
        let line = &self.text[start..line_end(self.text, start)];
        let mut walk = Walk::new(line);
        walk.levels(self.piece().levels[..level].iter().copied(), false);
        !self.is_apart() && runs_on(walk.rest(line).trim_start_matches(' '))
    }

    /// Whether an item starts in the piece, with its text on the line below its marker.
    pub(super) fn is_below_marker(self) -> bool {
        let content = self.piece().content.start as usize;
        self.piece().has_marker()
            && !self.has_heading_marker()
            && self.block_start() < line_start(self.text, content)
    }

    pub(super) fn has_heading_marker(self) -> bool {
        heading_start(self) < self.piece().content.start as usize
    }

    /// Whether the piece is code without any line: its fence, or what is after the code, comes next.
    pub(super) fn has_no_line(self) -> bool {
        let content = self.piece().content;
        let next = content.start as usize;
        matches!(self.piece().kind, PieceKind::Code(_))
            && content.is_empty()
            && line_start(self.text, next) == next
            && !is_blank(&self.text[next..line_end(self.text, next)])
    }

    /// Byte `caret`, or the end of the prefix of its line if it is before that.
    pub(super) fn after_prefix(self, caret: usize) -> usize {
        let content = self.piece().content.start as usize;
        if caret < content {
            return caret;
        }
        let line = line_start(self.text, caret).max(content);
        caret.max(line + self.piece().line_prefix(self.text, line))
    }

    /// What the line of code or HTML that byte `at` is on lacks of the prefix of the piece, if there is
    /// nothing but indent before `at`. A blank line can be without it, but not one with text.
    pub(super) fn missing_prefix(self, at: usize) -> String {
        let piece = self.piece();
        let own = &self.text[line_start(self.text, at)..at];
        let is_plain = matches!(
            piece.kind,
            PieceKind::Code(_) | PieceKind::Html | PieceKind::Source
        );
        if !is_plain || !is_blank(own) {
            return String::new();
        }
        let mut walk = Walk::new(own);
        let has_levels = walk.levels(piece.levels.iter().copied(), false);
        // Fenced code can do without the indent of its fence.
        let indent = match piece.kind {
            PieceKind::Code(None) => piece.code_indent(),
            _ => 0,
        };
        if has_levels && walk.indent(indent) == indent {
            return String::new();
        }
        let prefix = piece.prefix(self.text);
        if let Some(missing) = prefix.strip_prefix(own) {
            return missing.to_owned();
        }
        let mut walk = Walk::new(own);
        walk.go_to(own.len());
        " ".repeat(prefix.len().saturating_sub(walk.column()))
    }

    /// The indent that code still needs before byte `at` when what comes after it goes: a tab there is partly
    /// that indent and partly in the code.
    pub(super) fn indent_in_tab(self, at: usize) -> String {
        let piece = self.piece();
        let start = line_start(self.text, at);
        let line = &self.text[start..line_end(self.text, start)];
        let mut walk = Walk::new(line);
        let is_first = start < piece.content.start as usize;
        let has_levels = walk.levels(piece.levels.iter().copied(), is_first && piece.has_marker());
        walk.indent(piece.code_indent());
        if piece.kind != PieceKind::Code(None) || !has_levels || start + walk.bytes() != at {
            return String::new();
        }
        let mut own = Walk::new(line);
        own.go_to(at - start);
        " ".repeat(walk.column() - own.column())
    }

    /// The space that a bare `>` before byte `at` lacks. Markdown takes the first space after it for a
    /// part of the marker, so one typed there would not show.
    pub(super) fn missing_space(self, at: usize) -> &'static str {
        let own = &self.text[line_start(self.text, at)..at];
        let prefix = self.piece().prefix(self.text);
        let is_plain = matches!(
            self.piece().kind,
            PieceKind::Code(_) | PieceKind::Html | PieceKind::Source
        );
        let is_bare = is_plain && own.ends_with('>') && prefix.trim_end() == own && prefix != own;
        if is_bare { " " } else { "" }
    }

    /// The innermost item, if nothing is between it and the text.
    pub(super) fn item(self) -> Option<(usize, Item)> {
        match self.piece().levels.last()? {
            Level::Item(item) => Some((self.piece().levels.len() - 1, *item)),
            Level::Quote => None,
        }
    }

    /// The pieces of the item at `level` around the piece.
    pub(super) fn item_pieces(self, level: usize) -> Range<usize> {
        let pieces = &self.split.pieces;
        let start = (0..=self.piece).rev();
        let start = start
            .into_iter()
            .find(|&at| starts(&pieces[at], level))
            .unwrap_or(self.piece);
        let end = (start + 1..pieces.len())
            .find(|&at| {
                let levels = &pieces[at].levels;
                !matches!(levels.get(level), Some(Level::Item(_)))
                    || (0..=level).any(|level| starts(&pieces[at], level))
            })
            .unwrap_or(pieces.len());
        start..end
    }

    /// Whether `pieces`, an item, end in code that only the end of the item closes. Outside it, that code
    /// would go on in the text below.
    pub(super) fn is_open_at_end(self, pieces: &Range<usize>) -> bool {
        let last = &self.split.pieces[pieces.end - 1];
        let is_open = matches!(last.kind, PieceKind::Code(Some(fence)) if !fence.closed);
        is_open && pieces.end < self.split.pieces.len()
    }

    /// Whether the item at `level`, which starts in the piece, has nothing on the line of its marker.
    pub(super) fn is_marker_alone(self, level: usize) -> bool {
        let line = &self.text[self.block_start()..];
        let line = &line[..line_end(line, 0)];
        let mut walk = Walk::new(line);
        walk.levels(self.piece().levels[..=level].iter().copied(), true);
        is_blank(&walk.rest(line)) || self.piece().kind == PieceKind::Empty
    }

    /// The marker of the item at `level`, which starts in the piece.
    pub(super) fn marker(self, level: usize) -> Option<Marker<'a>> {
        let Level::Item(item) = self.piece().levels.get(level)? else {
            return None;
        };
        let mut start = self.block_start();
        let content = self.piece().content.start as usize;
        let (line, mut walk) = loop {
            let end = line_end(self.text, start);
            let line = &self.text[start..end];
            let mut walk = Walk::new(line);
            walk.levels(self.piece().levels[..level].iter().copied(), true);
            // An item in a quote can start on a line below the marker of the quote.
            if end > content || !is_blank(&line[walk.bytes()..]) {
                break (line, walk);
            }
            start = end;
        };
        let outer = walk.column();
        let source = line[walk.bytes()..].trim_start_matches([' ', '\t']);
        walk.go_to(line.len() - source.len());
        let indent = walk.column() - outer;
        let digits = source.bytes().take_while(u8::is_ascii_digit).count();
        Some(Marker {
            indent,
            number: source[..digits].parse().ok(),
            sign: source.get(digits..=digits)?,
            gap: item.width.saturating_sub(indent + digits + 1).max(1),
        })
    }

    /// The marker of an item after the one at `level`, which starts in the piece. In a list that has
    /// the same number everywhere, the new item has it too.
    pub(super) fn next_marker(self, level: usize) -> Option<Marker<'a>> {
        self.marker_below(level, 1)
    }

    /// As `next_marker`, for the last of `count` new items.
    pub(super) fn marker_below(self, level: usize, count: u64) -> Option<Marker<'a>> {
        let marker = self.marker(level)?;
        let before = self
            .item_before(level)
            .and_then(|start| self.at_piece(start).marker(level));
        let is_same = before.is_some_and(|before| before.number == marker.number);
        Some(if is_same {
            marker
        } else {
            marker.further(count)
        })
    }

    /// The first piece of the item before the one at `level`, which starts in the piece. An item with
    /// another kind of marker is in another list.
    pub(super) fn item_before(self, level: usize) -> Option<usize> {
        let before = self.at_piece(self.piece.checked_sub(1)?);
        let is_first = (0..level).any(|level| starts(self.piece(), level));
        let is_item = matches!(before.piece().levels.get(level), Some(Level::Item(_)));
        let start = (!is_first && is_item).then(|| before.item_pieces(level).start)?;
        let sign = |at: Self| at.marker(level).map(|marker| marker.sign);
        (sign(self.at_piece(start)) == sign(self)).then_some(start)
    }

    /// The text from byte `from` to the end of `pieces`, with their levels changed. Also gives where
    /// byte `caret` is in it. When `from` is not the start of a line, the rest of that line stays.
    pub(super) fn relevel(
        self,
        from: usize,
        pieces: Range<usize>,
        caret: usize,
        change: impl Fn(&Piece) -> Relevel,
    ) -> (String, usize) {
        let mut out = String::new();
        let mut place = 0;
        for at in pieces {
            let spot = self.at_piece(at);
            let change = change(spot.piece());
            let (start, end) = (spot.block_start(), spot.piece().range.end as usize);
            let mut line = from.max(spot.piece().range.start as usize);
            while line < end {
                let next = line_end(self.text, line);
                let source = &self.text[line..next];
                let written = out.len();
                if line == line_start(self.text, line) {
                    out.push_str(&relevel_line(source, spot.piece(), &change, line == start));
                } else {
                    out.push_str(source);
                }
                if (line..next).contains(&caret) || caret == next {
                    // In an indent that got shorter, the caret stays on the line.
                    place = out.len().saturating_sub(next - caret).max(written);
                }
                line = next;
            }
        }
        (out, place)
    }

    /// The change of the lines of the document from byte `start` to byte `end` to `new`, with the
    /// caret at `caret` in it.
    pub(super) fn changed(self, range: Range<usize>, new: &str, caret: usize) -> Edited {
        changed(&self.text[range.clone()], range.start, new, caret)
    }
}

/// Whether an item at `level` starts in `piece`.
pub(super) fn starts(piece: &Piece, level: usize) -> bool {
    matches!(piece.levels.get(level), Some(Level::Item(item)) if item.starts)
}

/// `line` of `piece` with its levels changed. `is_first` is set for the line that items start on.
fn relevel_line(line: &str, piece: &Piece, change: &Relevel, is_first: bool) -> String {
    let (outer, inner) = piece.levels.split_at(change.at.min(piece.levels.len()));
    let gone = &inner[..change.drop.min(inner.len())];
    let mut walk = Walk::new(line);
    // A line of a paragraph can be without the levels, and stays so.
    let has_marker = is_first && piece.has_marker();
    if !walk.levels(outer.iter().copied(), has_marker) {
        return line.to_owned();
    }
    let before = walk.taken(line);
    let has_all = walk.levels(gone.iter().copied(), has_marker);
    let written = if is_first {
        &change.first
    } else {
        &change.rest
    };
    let mut column = Walk::new(&before);
    column.go_to(before.len());
    let is_shifted = (column.column() + written.len()) % TAB != walk.column() % TAB;
    // A tab in the indent is as wide as its place on the line says.
    let rest = if is_shifted {
        walk.rest_in_spaces(line, walk.column())
    } else {
        walk.rest(line)
    };
    let is_empty = rest.trim_matches([' ', '\t', '\r', '\n']).is_empty();
    if !has_marker && is_empty {
        let is_quote = gone.contains(&Level::Quote) && has_all;
        return if is_quote {
            // A quote that comes in its place goes on through a blank line.
            before + change.rest.trim_end() + &rest
        } else {
            line.to_owned()
        };
    }
    if !has_all && !has_marker {
        return line.to_owned();
    }
    let levels = change.at..change.at + gone.len();
    let is_marker = has_marker && levels.into_iter().any(|level| starts(piece, level));
    let new = if is_marker {
        &change.first
    } else {
        &change.rest
    };
    // The gap after a marker without text goes with it.
    let rest = if is_marker && is_empty && new.is_empty() {
        rest.trim_start_matches([' ', '\t'])
    } else {
        &rest
    };
    [before.as_str(), new, rest].concat()
}

/// Whether `line` after a line of text is read as more of that text.
pub(super) fn runs_on(line: &str) -> bool {
    let text = ["x\n", line].concat();
    let pieces = split(&text).pieces;
    !is_blank(line)
        && pieces.first().is_some_and(|first| {
            first.range.end as usize > "x\n".len() || first.kind != PieceKind::Paragraph
        })
}

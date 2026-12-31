//! Backspace at the start of a block, and Delete at the end of one.

use nagira_core::ByteRange;
use nagira_core::newline::is_break;

use super::enter::heading_start;
use super::levels::{Relevel, runs_on, starts};
use super::lists::{leave_item, leave_quote};
use super::paragraph::Paragraph;
use super::{Edited, Gap, Kept, Spot, is_blank};
use crate::indent::Walk;
use crate::pieces::{Level, Piece, PieceKind, Place, line_end, line_start, trim_break};

/// Deletes what is before the text of the piece: its marker, a level around it, or the line breaks up to
/// the block above. `gap` is what the last split of text left.
#[must_use]
pub fn backspace_at_start(at: Spot<'_>, gap: Option<&Gap>) -> Option<Edited> {
    keep_both(at, at.piece.saturating_sub(1), gap, delete_before)
}

/// Makes an edit at `at` that can join the pieces `first` and the one after it. Their formulas stay formulas.
fn keep_both(
    at: Spot<'_>,
    first: usize,
    gap: Option<&Gap>,
    rule: impl Fn(Spot<'_>, Option<&Gap>) -> Option<Edited>,
) -> Option<Edited> {
    let pieces = first..(first + 2).min(at.split.pieces.len());
    let kept = Kept {
        gap: gap.cloned(),
        ..Kept::default()
    };
    at.keeping(
        pieces,
        (ByteRange::default(), ""),
        &kept,
        |ground, at, _| rule(at, ground.kept.gap.as_ref()),
    )
}

fn delete_before(at: Spot<'_>, gap: Option<&Gap>) -> Option<Edited> {
    let piece = at.piece();
    match piece.kind {
        PieceKind::Table | PieceKind::Cell | PieceKind::Rule => return None,
        PieceKind::Code(_) | PieceKind::Html | PieceKind::Source => return leave_code(at),
        PieceKind::Heading(_) => return Some(leave_heading(at)),
        PieceKind::Paragraph | PieceKind::Empty => {}
    }
    let innermost = piece.levels.len().checked_sub(1);
    if innermost.is_some_and(|level| starts(piece, level)) {
        return leave_item(at, piece.content.start);
    }
    if piece.levels.last() == Some(&Level::Quote) && starts_quote(at) {
        return Some(leave_quote(at));
    }
    let Some(before) = at.piece.checked_sub(1) else {
        // Blank lines at the start of the document.
        let line = line_start(at.text, piece.content.start as usize);
        return (line > 0)
            .then(|| at.changed(0..line, "", 0))
            .map(|edited| Edited {
                caret: piece.content.start - line as u32,
                ..edited
            });
    };
    let above = at.at_piece(before);
    match above.piece().kind {
        PieceKind::Rule => Some(delete_rule(at, above)),
        PieceKind::Table | PieceKind::Cell => None,
        PieceKind::Code(_) | PieceKind::Html | PieceKind::Source => {
            Some(Edited::moved(above.piece().content.end as usize))
        }
        PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty => join(above, at, gap),
    }
}

/// Joins the text of the next piece to the end of this one, without its marker. `gap` is what the last
/// split of text left.
#[must_use]
pub fn delete_at_end(at: Spot<'_>, gap: Option<&Gap>) -> Option<Edited> {
    keep_both(at, at.piece, gap, delete_after)
}

fn delete_after(at: Spot<'_>, gap: Option<&Gap>) -> Option<Edited> {
    let next = at.piece + 1;
    let after = at.at_piece(next);
    let next = at.split.pieces.get(next)?;
    if matches!(next.place, Place::Middle | Place::Last) {
        return Some(join_lines(after));
    }
    let has_text = |piece: &Piece| {
        matches!(
            piece.kind,
            PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty
        )
    };
    match next.kind {
        PieceKind::Table | PieceKind::Cell => None,
        PieceKind::Rule => {
            let caret = at.piece().content.end;
            let edited = delete_lines(after, after.block_start());
            Some(Edited { caret, ..edited })
        }
        _ if has_text(at.piece()) && has_text(next) => join(at, after, gap),
        _ => {
            let start = next.content.start as usize;
            Some(Edited::moved(start + next.line_prefix(at.text, start)))
        }
    }
}

/// Backspace at the start of code, HTML or source: code without text goes, and else the caret goes to
/// the end of what is above.
fn leave_code(at: Spot<'_>) -> Option<Edited> {
    let piece = at.piece();
    if matches!(piece.place, Place::Middle | Place::Last) {
        return Some(join_lines(at));
    }
    if matches!(piece.kind, PieceKind::Code(_)) && piece.content.is_empty() {
        return Some(at.changed(text_start(at)..at.block_end(), "", 0));
    }
    let above = at.at_piece(at.piece.checked_sub(1)?);
    match above.piece().kind {
        PieceKind::Table | PieceKind::Cell => None,
        PieceKind::Rule => {
            let edited = delete_rule(at, above);
            Some(edited)
        }
        _ => Some(Edited::moved(above.piece().content.end as usize)),
    }
}

/// Deletes the line break between two pieces of one block, with the prefix after it.
fn join_lines(at: Spot<'_>) -> Edited {
    let line = at.piece().content.start as usize;
    let start = trim_break(at.text, line_start(at.text, line));
    let prefix = at.piece().line_prefix(at.text, line);
    let above = line_start(at.text, start);
    if above + at.piece().line_prefix(at.text, above) == start {
        // The line above has no code, so this one keeps its own start.
        return at.changed(above..line, "", prefix);
    }
    at.changed(start..line + prefix, "", 0)
}

/// Where the text of the first line of the piece starts, after its levels.
pub(super) fn text_start(at: Spot<'_>) -> usize {
    let start = at.block_start();
    let mut walk = Walk::new(&at.text[start..line_end(at.text, start)]);
    walk.levels(at.piece().levels.iter().copied(), at.piece().has_marker());
    let task = match at.item() {
        Some((_, item)) if item.starts && item.task.is_some() => "[ ] ".len(),
        _ => 0,
    };
    // Without text, nothing has to come after the box.
    (start + walk.bytes() + task).min(line_end(at.text, start))
}

/// Makes a paragraph of a heading.
fn leave_heading(at: Spot<'_>) -> Edited {
    let content = at.piece().content;
    let text = &at.text[content.start as usize..content.end as usize];
    let levels = at.piece().levels.len();
    let (start, end) = (heading_start(at), at.block_end());
    let mut new = text.to_owned();
    let next = line_end(at.text, end);
    if at.has_text_below(end) && follows_text(at, next) {
        new.push_str(&at.blank_line(levels));
    }
    let is_first = (0..levels).any(|level| starts(at.piece(), level));
    if is_first || !at.is_below_text() {
        return at.changed(start..end, &new, 0);
    }
    let blank = [
        at.ending.as_str(),
        &at.piece().level_prefix(at.text, levels),
    ]
    .concat();
    at.changed(start..end, &(blank.clone() + &new), blank.len())
}

/// Whether the line at byte `line` would be read as more of the paragraph of the piece.
fn follows_text(at: Spot<'_>, line: usize) -> bool {
    let source = &at.text[line..line_end(at.text, line)];
    let mut walk = Walk::new(source);
    walk.levels(at.piece().levels.iter().copied(), false);
    runs_on(&walk.rest(source))
}

/// Whether the piece is the first in its innermost quote.
fn starts_quote(at: Spot<'_>) -> bool {
    let start = at.block_start();
    let above = &at.text[line_start(at.text, trim_break(at.text, start))..start];
    let levels = &at.piece().levels;
    let Some(before) = at
        .piece
        .checked_sub(1)
        .map(|before| &at.split.pieces[before])
    else {
        return true;
    };
    let is_same = before.levels.len() >= levels.len()
        && before.levels[levels.len() - 1] == Level::Quote
        && Walk::new(above).levels(levels.iter().copied(), false);
    !is_same
}

/// Deletes the rule `above` this piece. The caret stays.
fn delete_rule(at: Spot<'_>, above: Spot<'_>) -> Edited {
    let edited = delete_lines(above, above.block_start());
    // The blank line in its place can be longer than a rule with tabs before it.
    let caret = edited.made.moved(at.piece().content.start);
    Edited { caret, ..edited }
}

/// Deletes the piece, a rule, whose first line starts at byte `start`.
fn delete_lines(at: Spot<'_>, start: usize) -> Edited {
    let levels = at.piece().levels.len();
    if (0..levels).any(|level| starts(at.piece(), level)) {
        return at.changed(text_start(at)..at.block_end(), "", 0);
    }
    let end = at.piece().range.end as usize;
    let needs_blank = at.is_below_text() && follows_text(at, end);
    let blank = if needs_blank {
        at.line_above(levels)
    } else {
        String::new()
    };
    at.changed(start..end, &blank, 0)
}

/// Joins the text of `after` to the end of `before`, as if the characters between had been deleted.
/// What is nested in an item that goes this way comes out with it.
fn join(before: Spot<'_>, after: Spot<'_>, gap: Option<&Gap>) -> Option<Edited> {
    let (piece, next) = (before.piece(), after.piece());
    let first = (0..next.levels.len()).find(|&level| starts(next, level));
    let pieces = first.map_or(after.piece..after.piece + 1, |level| {
        after.item_pieces(level)
    });
    if after.is_open_at_end(&pieces) {
        return None;
    }
    let start = piece.range.start as usize;
    let (mut new, caret) = {
        let gap = gap.filter(|gap| gap.at == next.content.start);
        joined(before, &lines_of(before, after), gap)
    };
    new.push_str(&before.text[piece.content.end as usize..before.block_end()]);
    let from = after.block_end();
    let end = after.split.pieces[pieces.end - 1].range.end as usize;
    let gone = |piece: &Piece| {
        let at = first.unwrap_or(piece.levels.len());
        let levels = at..next.levels.len().min(piece.levels.len());
        levels.take_while(|&level| !starts(piece, level)).count()
    };
    let below = after.split.pieces.get(after.piece + 1);
    // The next item of the list that the text is in needs no blank line, whatever its number is.
    let is_next_item = below.is_some_and(|below| {
        let level = (0..below.levels.len()).find(|&level| starts(below, level));
        let level = level.map(|level| level - gone(below).min(level));
        level.is_some_and(|level| matches!(piece.levels.get(level), Some(Level::Item(_))))
    });
    let (rest, _) = after.relevel(from, pieces, from, |piece| Relevel {
        at: first.unwrap_or(piece.levels.len()),
        drop: gone(piece),
        ..Relevel::default()
    });
    let shared = piece.levels.iter().zip(&next.levels);
    let shared = shared
        .take_while(|(a, b)| **a == Level::Quote && a == b)
        .count();
    let own_line = line_end(&rest, 0);
    let below = if own_line < rest.len() {
        &rest[own_line..line_end(&rest, own_line)]
    } else {
        &before.text[end..line_end(before.text, end)]
    };
    let mut walk = Walk::new(below);
    walk.levels(piece.levels[..shared].iter().copied(), false);
    if !is_next_item && runs_on(&walk.rest(below)) {
        new.push_str(&before.blank_line(shared));
    }
    new.push_str(&rest);
    Some(before.changed(start..end, &new, caret))
}

/// The lines of the piece up to the end of its text, with `text` after that. Also gives where the two
/// meet, or where the caret was in the spaces of `gap`.
pub(super) fn joined(at: Spot<'_>, text: &str, gap: Option<&Gap>) -> (String, usize) {
    let piece = at.piece();
    let start = piece.range.start;
    let own = &at.text[start as usize..piece.content.end as usize];
    if piece.content.is_empty() || text.is_empty() {
        // A marker alone has no space after it.
        let is_marker = piece.content.is_empty() && !own.is_empty() && !own.ends_with([' ', '\t']);
        let gap = if is_marker && !text.is_empty() {
            " "
        } else {
            ""
        };
        return ([own, gap, text].concat(), own.len() + gap.len());
    }
    let source = [own, " ", text].concat();
    let mut whole = piece.clone();
    whole.range = ByteRange::new(0, source.len() as u32);
    whole.content = ByteRange::new(piece.content.start - start, source.len() as u32);
    let paragraph = Paragraph::from_source(&source, whole, &at.split.definitions);
    let space = ByteRange::new(own.len() as u32, own.len() as u32 + 1);
    let edited = paragraph.delete(space, &Kept::default());
    let mut joined = edited.made.apply(&source).unwrap_or_default();
    let mut caret = edited.caret as usize;
    // Together, the texts can be a formula, an image or a link that goes with the space. Only marks can go with it.
    let letters = |text: &str| {
        let letters = text.chars().filter(|char| !" *_~`".contains(*char));
        letters.count()
    };
    if letters(&joined) != letters(&source) {
        (joined, caret) = ([own, text].concat(), own.len());
    }
    // Two pieces of code with other marks: right beside each other, neither would be code.
    let before_text = joined.strip_suffix(text);
    let between_code = before_text
        .filter(|before| before.ends_with('`') && text.starts_with('`'))
        .map(str::len);
    let Some(Gap { before, after, .. }) = gap.filter(|_| !is_marker_alone(own)) else {
        if let Some(at) = between_code {
            joined.insert(at, ' ');
        }
        return (joined, caret);
    };
    // Marks that are still there would stop working with a space inside them.
    let is_mark = |c: char| matches!(c, '*' | '_' | '~' | '`');
    let is_beside_mark = joined[..caret].ends_with(is_mark) || joined[caret..].starts_with(is_mark);
    if between_code.is_some() || is_beside_mark || has_other_code(own, text) {
        let spaced = [own, before, after, text].concat();
        return (spaced, own.len() + before.len());
    }
    joined.insert_str(caret, &[before.as_str(), after].concat());
    (joined, caret + before.len())
}

/// Whether code ends `before` and starts `after` with other marks, so that they were never one piece.
fn has_other_code(before: &str, after: &str) -> bool {
    let closing = before.len() - before.trim_end_matches('`').len();
    let opening = after.len() - after.trim_start_matches('`').len();
    closing > 0 && opening > 0 && closing != opening
}

/// Whether the last line of `text` would be the marker of an item or heading if a space came after it.
fn is_marker_alone(text: &str) -> bool {
    // A marker can be right after that of a quote.
    let is_space = [' ', '\t', '>'];
    let line = text[line_start(text, text.len())..].trim_end_matches([' ', '\t']);
    let word = line.rsplit(is_space).next().unwrap_or(line);
    let is_number = |word: &str| {
        let number = word.strip_suffix(['.', ')']);
        number.is_some_and(|number| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        })
    };
    let is_marker = matches!(word, "*" | "+" | "-")
        || (!word.is_empty() && word.bytes().all(|byte| byte == b'#'))
        || is_number(word);
    let before = &line[..line.len() - word.len()];
    let mut words = before.split(is_space).filter(|word| !word.is_empty());
    is_marker && words.all(|word| matches!(word, "*" | "+" | "-") || is_number(word))
}

/// The text of `after` as it is written in `before`. A heading is one line, unless it is underlined.
pub(super) fn lines_of(before: Spot<'_>, after: Spot<'_>) -> String {
    let piece = after.piece();
    let is_line = matches!(before.piece().kind, PieceKind::Heading(_))
        && heading_start(before) < before.piece().content.start as usize;
    let prefix = before.piece().prefix(before.text);
    let breaks = if is_line {
        Paragraph::new(after).breaks()
    } else {
        Vec::new()
    };
    let end = piece.content.end as usize;
    let mut at = piece.content.start as usize;
    let mut out = String::new();
    while at < end {
        let next = line_end(after.text, at).min(end);
        let start = (at + piece.line_prefix(after.text, at)).min(next);
        let line = &after.text[start..next];
        let words = line.trim_end_matches(is_break);
        if is_line && words.len() < line.len() {
            let is_break =
                words.ends_with('\\') && breaks.binary_search(&(start + words.len() - 1)).is_ok();
            let words = &words[..words.len() - usize::from(is_break)];
            out.push_str(words.trim_end_matches([' ', '\t']));
            out.push(' ');
        } else {
            out.push_str(line);
        }
        if !is_line && words.len() < line.len() {
            out.push_str(&prefix);
        }
        at = next;
    }
    if is_blank(&out) { String::new() } else { out }
}

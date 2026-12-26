//! Making paragraphs and headings of each other.

use nagira_core::newline::{LineEnding, is_break};

use super::super::Spot;
use super::super::enter::heading_start;
use super::super::shown::{IMAGE, Shown, read};
use super::super::signs::Tex;
use super::BlockType;
use super::draft::{Becomes, Part, Step};
use super::items::without_marker;
use crate::inline::{InlineKind, inlines_with_math};
use crate::pieces::{Level, PieceKind, line_end, split, trim_break};

/// The highest level that an underline can make.
const UNDERLINED: u8 = 2;

/// The marks of an underline that has no other to follow.
const UNDERLINE_LENGTH: usize = 3;

/// The marker of a heading.
pub(super) fn marker(level: u8) -> String {
    "#".repeat(level.into()) + " "
}

/// Whether the block, which is not of type `to`, can be made that.
pub(super) fn can_be(at: Spot<'_>, to: BlockType) -> bool {
    // A box is only before plain text: the marker after it would show.
    to == BlockType::Paragraph || at.starting_task().is_none()
}

/// Makes a heading a paragraph, and takes a paragraph out of the item that it starts.
pub(super) fn paragraph(at: Spot<'_>) -> Option<Step> {
    if matches!(at.piece().kind, PieceKind::Heading(_)) {
        if !is_plain_alone(at) {
            return None;
        }
        return Some(words(at, without_marks(at), PieceKind::Paragraph));
    }
    let (level, _) = at.item()?;
    Some(without_marker(at, level))
}

/// Whether the text of a heading is text without the marker too, or that of an item, and not a rule, HTML or the like.
/// Such as `<!--` would take in the blocks below it, so that nothing could be said about those.
pub(super) fn is_plain_alone(at: Spot<'_>) -> bool {
    if !matches!(at.piece().kind, PieceKind::Heading(_)) {
        return true;
    }
    let pieces = split(&at.piece().unprefixed(at.text)).pieces;
    pieces.iter().all(|piece| {
        matches!(piece.kind, PieceKind::Paragraph | PieceKind::Empty)
            && !piece.levels.contains(&Level::Quote)
    })
}

/// Makes a paragraph a heading, or changes the level of one.
pub(super) fn heading(at: Spot<'_>, level: u8) -> Option<Step> {
    if !can_be(at, BlockType::Heading(level)) {
        return None;
    }
    let parts = match at.piece().kind {
        PieceKind::Heading(was) if at.has_heading_marker() => with_other_marker(at, was, level),
        PieceKind::Heading(_) if level <= UNDERLINED => vec![other_underline(at, level)?],
        PieceKind::Heading(_) => {
            let mut parts = with_marker(at, level)?;
            parts.extend(without_marks(at));
            parts
        }
        _ if level <= UNDERLINED && at.has_breaks() => vec![underline(at, level)],
        _ => with_marker(at, level)?,
    };
    Some(words(at, parts, PieceKind::Heading(level)))
}

fn words(at: Spot<'_>, parts: Vec<Part>, kind: PieceKind) -> Step {
    Step {
        pieces: at.piece..at.piece + 1,
        level: None,
        parts,
        becomes: Becomes::Words(kind),
    }
}

/// Takes the marker and the closing `#`s of a heading out, or its underline.
pub(super) fn without_marks(at: Spot<'_>) -> Vec<Part> {
    let content = at.piece().content;
    let (start, end) = (content.start as usize, content.end as usize);
    let marks = [heading_start(at)..start, end..at.block_end()];
    let marks = marks.into_iter().filter(|marks| !marks.is_empty());
    marks.map(|marks| Part::new(marks, "")).collect()
}

/// Changes the `#`s of a heading from level `was` to `level`, and as many closing ones.
fn with_other_marker(at: Spot<'_>, was: u8, level: u8) -> Vec<Part> {
    let (start, was) = (heading_start(at), usize::from(was));
    let marks = "#".repeat(level.into());
    let mut parts = vec![Part::new(start..start + was, marks.clone())];
    let end = at.piece().content.end as usize;
    let closing = at.text[end..at.block_end()].trim_end_matches([' ', '\t']);
    let count = closing.len() - closing.trim_end_matches('#').len();
    if count == was {
        let end = end + closing.len();
        parts.push(Part::new(end - count..end, marks));
    }
    parts
}

fn underline_mark(level: u8) -> &'static str {
    if level == 1 { "=" } else { "-" }
}

/// Changes the underline of a heading. It stays as long as it is.
fn other_underline(at: Spot<'_>, level: u8) -> Option<Part> {
    let content = at.piece().content.end as usize;
    let line = at.text[content..at.block_end()].trim_end_matches([' ', '\t']);
    let mark = line.chars().next_back()?;
    let length = line.len() - line.trim_end_matches(mark).len();
    let end = content + line.len();
    Some(Part::new(
        end - length..end,
        underline_mark(level).repeat(length),
    ))
}

/// Puts an underline below a paragraph. It has the prefix of the paragraph, also below a line without that.
fn underline(at: Spot<'_>, level: u8) -> Part {
    let prefix = at.piece().prefix(at.text);
    let marks = underline_mark(level).repeat(UNDERLINE_LENGTH);
    let line = [at.ending.as_str(), &prefix, &marks].concat();
    Part::after(at.piece().content.end as usize, line)
}

/// Puts a marker before the text, which becomes one line. `None` if a comment in a formula would take the lines below it
/// along.
fn with_marker(at: Spot<'_>, level: u8) -> Option<Vec<Part>> {
    let start = at.piece().content.start as usize;
    // The marker of an item or quote without text can be without a space after it.
    let is_bare = at.piece().kind == PieceKind::Empty
        && !at.text[..start].ends_with([' ', '\t', '\r', '\n'])
        && start > 0;
    let gap = if is_bare { " " } else { "" };
    let mut parts = vec![Part::new(start..start, [gap, &marker(level)].concat())];
    if at.has_breaks() {
        if has_comment_above(at) {
            return None;
        }
        parts.extend(in_one_line(at));
    }
    Some(parts)
}

/// Whether a formula in the piece has a comment on a line above its last one.
fn has_comment_above(at: Spot<'_>) -> bool {
    let inlines = inlines_with_math(at.text, at.piece(), &at.split.definitions);
    inlines.iter().any(|inline| match &inline.kind {
        InlineKind::Math { tex, .. } => Tex::new(tex, LineEnding::Lf, "", 0).has_comment_above(),
        _ => false,
    })
}

/// Makes a space of each line break in the text of the piece.
fn in_one_line(at: Spot<'_>) -> Vec<Part> {
    let piece = at.piece();
    let content = piece.content.start as usize..piece.content.end as usize;
    let shown = read(at.text, piece, &at.split.definitions).shown;
    let mut parts = Vec::new();
    let mut line = line_end(at.text, content.start);
    while line < content.end {
        let end = trim_break(at.text, line);
        let next = line_end(at.text, line).min(content.end);
        let own = &at.text[line + piece.line_prefix(at.text, line)..next];
        let indent = own.len() - own.trim_start_matches([' ', '\t']).len();
        let start = break_start(&shown, end);
        parts.push(Part::new(start..next - own.len() + indent, " "));
        line = next;
    }
    parts
}

/// Where what makes the line break at byte `at` starts: at the backslash or spaces of a hard one, or at the spaces
/// that do not show before a soft one. One in a formula or image has nothing more.
fn break_start(shown: &[Shown<'_>], at: usize) -> usize {
    let index = shown.partition_point(|shown| shown.range.end <= at);
    let own = shown.get(index).filter(|shown| shown.range.start <= at);
    let Some(own) = own.filter(|own| own.text != IMAGE) else {
        return at;
    };
    let hidden = shown[..index].iter().rev();
    let hidden = hidden.take_while(|shown| shown.text.is_empty());
    hidden
        .last()
        .map_or(own.range.start, |first| first.range.start)
}

impl Spot<'_> {
    /// Whether the box of the task that starts in the piece is checked, if one does.
    pub(super) fn starting_task(self) -> Option<bool> {
        self.item()
            .filter(|(_, item)| item.starts)
            .and_then(|(_, item)| item.task)
    }

    /// Whether the text of the piece is on several lines.
    fn has_breaks(self) -> bool {
        let content = self.piece().content;
        self.text[content.start as usize..content.end as usize].contains(is_break)
    }
}

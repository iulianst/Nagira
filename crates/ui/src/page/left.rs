//! What edits left in the document for later: it still counts after the caret went elsewhere and came
//! back.

use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{Backslashes, Gap, Kept};
use nagira_markdown::{Level, PieceKind, Split};

/// How many typed spaces are remembered. The oldest go first.
const MOST_SPACES: usize = 64;

/// The places are in the document as it is now, so each edit moves them.
#[derive(Clone, Debug, Default)]
pub(super) struct Left {
    /// The blank lines put above items without text.
    blanks: Vec<ByteRange>,
    /// The spaces that went where Enter split text last.
    pub gap: Option<Gap>,
    /// The backslashes typed in the block or cell with the caret.
    pub backslashes: Backslashes,
    /// Where the spaces are that were typed. Before a line break they are not seen.
    spaces: Vec<u32>,
}

impl Left {
    /// Moves the places with an edit. What it changed is forgotten. So are all typed backslashes, which [`Left::add`] gets
    /// from text that is typed.
    pub fn update(&mut self, made: &Replacement) {
        self.backslashes = Backslashes::default();
        self.blanks.retain_mut(|blank| {
            let is_below = made.range.end <= blank.start;
            if is_below {
                *blank = ByteRange::new(made.moved(blank.start), made.moved(blank.end));
            }
            is_below || blank.end <= made.range.start
        });
        self.spaces.retain_mut(|space| {
            let is_below = made.range.end <= *space;
            if is_below {
                *space = made.moved(*space);
            }
            is_below || *space < made.range.start
        });
        self.gap = self.gap.take().and_then(|mut gap| {
            // Text put in right at the place belongs to the text below.
            if gap.at > made.range.start {
                if gap.at < made.range.end {
                    return None;
                }
                gap.at = made.moved(gap.at);
            }
            Some(gap)
        });
    }

    /// Adds what the edit just made left. Returns what holds only until the caret moves.
    pub fn add(&mut self, mut kept: Kept) -> Kept {
        self.blanks.extend(kept.blank);
        if kept.gap.is_some() {
            self.gap.clone_from(&kept.gap);
        }
        self.backslashes = std::mem::take(&mut kept.backslashes);
        kept
    }

    /// Remembers the spaces of `new`, which was typed right before the end of `above`. Between its signs can be marks and the `\`
    /// of escapes.
    pub fn add_spaces(&mut self, above: &str, new: &str) {
        let mut written = above.bytes().enumerate().rev();
        for typed in new.bytes().rev() {
            let next = written.find(|(_, sign)| *sign == typed || !sign.is_ascii_punctuation());
            let Some((at, _)) = next.filter(|(_, sign)| *sign == typed) else {
                break;
            };
            let at = at as u32;
            if typed == b' ' && !self.spaces.contains(&at) {
                self.spaces.push(at);
            }
        }
        let count = self.spaces.len();
        self.spaces.drain(..count.saturating_sub(MOST_SPACES));
    }

    /// Whether the space before `caret` was typed.
    pub fn is_typed_space(&self, caret: u32) -> bool {
        self.spaces.iter().any(|space| space + 1 == caret)
    }

    /// What an undo gives back. It forgets the typed backslashes, so that none of the file is taken for one.
    pub fn undone(&self) -> Self {
        Self {
            backslashes: Backslashes::default(),
            ..self.clone()
        }
    }

    /// The blank line above the item without text in `piece`, if an edit put it there and the item can
    /// do without it once it has text.
    pub fn blank_above(&self, text: &str, split: &Split, piece: usize) -> Option<ByteRange> {
        let above = split.pieces.get(piece.checked_sub(1)?)?;
        let piece = &split.pieces[piece];
        let Some(Level::Item(item)) = piece.levels.last() else {
            return None;
        };
        // Other blocks can take in the line below them, and a paragraph takes in all numbers but 1.
        let is_text = matches!(
            above.kind,
            PieceKind::Paragraph | PieceKind::Heading(_) | PieceKind::Empty
        );
        let can_follow = item.number.is_none_or(|number| number == 1)
            || above.levels.len() >= piece.levels.len();
        if piece.kind != PieceKind::Empty || !item.starts || !is_text || !can_follow {
            return None;
        }
        let is_right_above = |blank: &&ByteRange| {
            let between = text.get(blank.end as usize..piece.content.start as usize);
            between.is_some_and(|between| !between.contains(['\r', '\n']))
        };
        self.blanks.iter().find(is_right_above).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagira_markdown::split;

    fn blank_above(text: &str) -> bool {
        let start = text.find("\n\n").expect("a blank line") as u32 + 1;
        let left = Left {
            blanks: vec![ByteRange::new(start, start + 1)],
            ..Left::default()
        };
        let split = split(text);
        left.blank_above(text, &split, split.pieces.len() - 1)
            .is_some()
    }

    #[test]
    fn a_blank_line_goes_only_where_the_item_can_do_without_it() {
        for (text, goes) in [
            ("- a\n\n  - ", true),
            ("1. a\n\n   1. ", true),
            ("1. a\n\n2. ", true),
            // A paragraph takes in the line below it, unless that starts with 1.
            ("a\n\n2. ", false),
            ("1. a\n\n   2. ", false),
            ("- a\n\n  - b", false),
            ("<div>\n\n- ", false),
            ("- a\n\n\n  - ", false),
        ] {
            assert_eq!(blank_above(text), goes, "{text:?}");
        }
    }
}

//! What a block of code says outside of its lines, and the code without what is around it.

use std::ops::Range;

use nagira_core::{ByteRange, newline};

use crate::pieces::{Piece, Place, line_end, trim_break};

/// Where the name of the language is in `info`, which is what follows a fence on its line. It is the first word, as it is
/// written: escapes and entities are not read.
#[must_use]
pub fn language_name(info: &str) -> Option<Range<usize>> {
    let trimmed = info.trim_start();
    let word = trimmed.trim_start_matches(['{', '.']);
    let is_in_name = |c: char| c.is_alphanumeric() || "+#-_.".contains(c);
    let (name, rest) = word.split_at(word.find(|c| !is_in_name(c)).unwrap_or(word.len()));
    // The first word is the name of something else in `title="a"`, and lines or an id in braces.
    let is_title = rest.starts_with("=\"") || rest.starts_with("='");
    let is_in_braces = trimmed[..trimmed.len() - word.len()].contains('{');
    let is_other = is_title || (is_in_braces && !name.starts_with(char::is_alphabetic));
    let start = info.len() - word.len();
    (!name.is_empty() && !is_other).then_some(start..start + name.len())
}

/// The code of the block that `pieces[first]` starts: without the marks and indents around it, with `\n` between its
/// lines, and without the line break that ends the last one.
#[must_use]
pub fn code_of(text: &str, pieces: &[Piece], first: usize) -> String {
    let mut code = String::new();
    for piece in pieces.get(first..).unwrap_or_default() {
        push_code(&mut code, text, piece);
        if matches!(piece.place, Place::Only | Place::Last) {
            // No closing fence follows, so the line break that ends the last line is part of the content.
            if piece.content.end == piece.range.end && code.ends_with('\n') {
                code.pop();
            }
            break;
        }
        code.push('\n');
    }
    // As the parser reads it.
    code.replace('\0', "\u{fffd}")
}

/// Adds the lines of `piece` to `code`.
fn push_code(code: &mut String, text: &str, piece: &Piece) {
    let mut at = piece.content.start as usize;
    let content = &text[at..piece.content.end as usize];
    for (line, ending) in newline::lines(content) {
        // An empty line has no prefix. It can be at the end of the line of the fence, which can be long.
        if !line.is_empty() {
            code.push_str(&line[piece.line_prefix(text, at)..]);
        }
        if !ending.is_empty() {
            code.push('\n');
        }
        at += line.len() + ending.len();
    }
}

/// What follows the fence that is the first one in `text[start..end]`, on its line. Before the fence there can only be
/// blanks and markers.
pub(crate) fn after_fence(text: &str, start: usize, end: usize) -> Option<ByteRange> {
    let fence = start + text.get(start..end)?.find(['`', '~'])?;
    // What follows it can be long, so it is not looked at from its end.
    let end = trim_break(text, line_end(text, fence));
    let info = text[fence..end].trim_start_matches(&text[fence..=fence]);
    Some(ByteRange::new((end - info.len()) as u32, end as u32))
}

#[cfg(test)]
mod tests;

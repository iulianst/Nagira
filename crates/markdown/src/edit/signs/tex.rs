//! The TeX of a formula as the lines it has in the document, and what can be changed on it so that signs hold it.

use nagira_core::newline::{LineEnding, normalize};

use crate::Signs;
use crate::math::is_escaped;

/// What an empty line can have.
const BLANKS: [char; 2] = [' ', '\t'];

/// A line of TeX in the document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::edit) struct Line {
    /// The line break before it and the quote marks and indents behind that, as they are written. The first line has
    /// none.
    pub start: String,
    pub text: String,
    /// Whether the edit wrote in it.
    pub is_edited: bool,
}

/// The lines of a formula. There is at least one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::edit) struct Tex {
    pub lines: Vec<Line>,
    /// The line with the caret, and the byte in that line.
    pub caret: (usize, usize),
}

impl Line {
    fn is_blank(&self) -> bool {
        is_blank_line(&self.text)
    }

    /// Whether it has nothing but spaces and signs that can wait. No block begins with these.
    fn is_waiting(&self) -> bool {
        let waits = |char: char| char.is_whitespace() || matches!(char, '\\' | '$');
        self.text.trim_matches(waits).is_empty()
    }

    /// Whether a comment is in it, which would take all that a joined line brings. A `%` with an escaped `\` before it
    /// is one too.
    fn has_comment(&self) -> bool {
        let mut signs = self.text.match_indices('%');
        signs.any(|(at, _)| !is_escaped(&self.text, at))
    }
}

impl Tex {
    /// `tex`, whose new lines start with `prefix`, with the caret at byte `caret`. All of it is new.
    pub fn new(tex: &str, ending: LineEnding, prefix: &str, caret: usize) -> Self {
        let caret = normalize(&tex[..caret], LineEnding::Lf);
        let tex = normalize(tex, LineEnding::Lf);
        let start = [ending.as_str(), prefix].concat();
        let lines = tex.split('\n').enumerate();
        Self {
            lines: lines
                .map(|(index, text)| Line {
                    start: if index == 0 { "" } else { &*start }.to_owned(),
                    text: text.to_owned(),
                    is_edited: true,
                })
                .collect(),
            caret: place_in(&caret),
        }
    }

    /// The TeX with `\n` between its lines.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            out.push_str(&line.text);
        }
        out
    }

    /// The TeX and the caret in it, without an empty first and last line.
    pub fn shown(&self) -> (String, usize) {
        let mut tex = self.clone();
        let last = tex.lines.len() - 1;
        if last > 0 {
            tex.keep_lines(|at, line| at != 0 && at != last || !line.is_blank());
        }
        let (line, byte) = tex.caret;
        let above = tex.lines.iter().take(line);
        let start: usize = above.map(|line| line.text.len() + 1).sum();
        (tex.text(), start + byte)
    }

    /// Whether a comment is on one of its lines, but for the last. In one line, it would take the lines below along.
    pub fn has_comment_above(&self) -> bool {
        let mut above = self.lines.iter().rev().skip(1);
        above.any(Line::has_comment)
    }

    /// Whether it has nothing but spaces, of any kind.
    pub fn is_blank(&self) -> bool {
        self.lines.iter().all(|line| line.text.trim().is_empty())
    }

    /// Without the empty lines, which would end the formula. The first and the last one stay if `signs` can have them:
    /// they are not empty in the document, since a sign is on them.
    pub fn without_empty_lines(mut self, signs: Signs) -> Self {
        let has_ends = signs != Signs::Dollar;
        let last = self.lines.len() - 1;
        if self.lines.iter().any(|line| !line.is_blank()) {
            self.keep_lines(|at, line| !line.is_blank() || has_ends && (at == 0 || at == last));
        }
        self
    }

    /// Takes the lines out that `is_kept` is not true for. The caret of one goes to the end of the line before it.
    fn keep_lines(&mut self, is_kept: impl Fn(usize, &Line) -> bool) {
        let caret = self.caret;
        let mut kept: Vec<Line> = Vec::with_capacity(self.lines.len());
        for (at, mut line) in std::mem::take(&mut self.lines).into_iter().enumerate() {
            let has_caret = caret.0 == at;
            if !is_kept(at, &line) {
                if has_caret {
                    let end = |last: &Line| (kept.len() - 1, last.text.len());
                    self.caret = kept.last().map_or((0, 0), end);
                }
                continue;
            }
            if has_caret {
                self.caret.0 = kept.len();
            }
            if kept.is_empty() {
                line.start.clear();
            }
            kept.push(line);
        }
        self.lines = kept;
    }

    /// Without what waits at its ends for more to be typed, since `signs` cannot hold it yet.
    pub fn without_waiting(mut self, signs: Signs) -> Self {
        let last = self.lines.iter().rposition(|line| !line.is_blank());
        let Some(last) = last.filter(|_| !matches!(signs, Signs::Ticks(_))) else {
            return self;
        };
        let text = &mut self.lines[last].text;
        if is_escaped(text, text.len()) {
            text.pop();
        }
        if signs == Signs::Dollars {
            let dollar = text.len().saturating_sub(1);
            if text.ends_with('$') && !is_escaped(text, dollar) {
                text.pop();
            }
            if self.lines[last].is_blank() && last > 0 {
                self.keep_lines(|at, _| at != last);
            }
        } else {
            self.trim();
        }
        let (line, byte) = self.caret;
        self.caret.1 = byte.min(self.lines[line].text.len());
        self
    }

    /// Takes the spaces at both ends off, of any kind, but not the one that makes a command with the `\` before it.
    fn trim(&mut self) {
        let has_text = |line: &Line| !line.text.trim().is_empty();
        let (Some(first), Some(last)) = (
            self.lines.iter().position(has_text),
            self.lines.iter().rposition(has_text),
        ) else {
            return;
        };
        self.keep_lines(|at, _| (first..=last).contains(&at));
        if let Some(Line { text, .. }) = self.lines.last_mut() {
            let end = text.trim_end().len();
            let space = text[end..].chars().next();
            let command = space.filter(|_| is_escaped(text, end));
            text.truncate(end + command.map_or(0, char::len_utf8));
        }
        if let Some(Line { text, .. }) = self.lines.first_mut() {
            let gone = text.len() - text.trim_start().len();
            text.drain(..gone);
            if self.caret.0 == 0 {
                self.caret.1 = self.caret.1.saturating_sub(gone);
            }
        }
    }

    /// With a space in place of the line break before each line that was edited, and of the one behind the last of them
    /// too if `with_next` is set. `None` if there is no such break, or if a comment would take the line behind it along. A
    /// line that waits stays below a comment.
    pub fn joined(&self, with_next: bool) -> Option<Self> {
        let mut out = Self {
            lines: Vec::with_capacity(self.lines.len()),
            caret: self.caret,
        };
        let mut is_changed = false;
        for (at, line) in self.lines.iter().enumerate() {
            // An empty last line is where the sign stands, so its break is the one behind what was edited.
            let is_end = at + 1 == self.lines.len() && line.is_blank();
            let is_behind = line.is_edited || at > 0 && self.lines[at - 1].is_edited;
            let goes = line.is_edited && !is_end || with_next && is_behind;
            // The lines before the one above were asked when that was joined with them.
            let is_below_comment = at > 0 && self.lines[at - 1].has_comment();
            let stays = !goes || is_below_comment && line.is_waiting();
            let index = out.lines.len();
            let Some(last) = out.lines.last_mut().filter(|_| !stays) else {
                if self.caret.0 == at {
                    out.caret.0 = index;
                }
                out.lines.push(line.clone());
                continue;
            };
            if is_below_comment {
                return None;
            }
            is_changed = true;
            last.text.push(' ');
            let text = line.text.trim_start_matches(BLANKS);
            if self.caret.0 == at {
                let gone = line.text.len() - text.len();
                let byte = last.text.len() + self.caret.1.saturating_sub(gone);
                out.caret = (index - 1, byte);
            }
            last.text.push_str(text);
        }
        is_changed.then_some(out)
    }
}

/// Whether `line` has nothing but spaces and tabs.
pub(in crate::edit) fn is_blank_line(line: &str) -> bool {
    line.trim_matches(BLANKS).is_empty()
}

/// The line that `text` ends in, and how much of that line it has.
fn place_in(text: &str) -> (usize, usize) {
    let start = text.rfind('\n').map_or(0, |at| at + 1);
    (text[..start].matches('\n').count(), text.len() - start)
}

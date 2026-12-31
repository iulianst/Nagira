//! The lines of code, HTML and source that an edit writes. Each one needs the quote marks and the indents around the
//! block, but a blank line can be without most of them, and a line that begins with a letter without some. Once other
//! text is on such a line, it would leave its item, or lose spaces of its own. So each line that an edit writes is read
//! again, in one place, and gets what it lacks only if it does not read as it has to.

use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::{LineEnding, normalize};

use super::delete_between::level_of;
use super::fences::with_longer_fences;
use super::{Edited, Kept, Spot, changed, edited};
use crate::indent::{CODE_INDENT, Walk};
use crate::pieces::{Level, PieceKind, Place, line_end, line_start, trim_break};

/// The start of the first line that an edit writes.
pub(super) struct Start<'a> {
    /// What is on the line before the edit.
    pub own: &'a str,
    /// The column where the markers of items end that are on the line.
    pub markers: Option<usize>,
    /// Whether text without the indent of the fence would be out of an item.
    pub needs_fence_indent: bool,
}

/// Lines of code with their prefixes.
#[derive(Default)]
pub(super) struct Lines {
    pub text: String,
    /// Where the caret is in `text`.
    pub caret: usize,
    /// Whether the caret is on a blank line at an edge of indented code. That line is in no block, but text typed there
    /// goes on with the code.
    pub is_row: bool,
}

/// The lines of code that an edit is on, without prefixes. Each line break is a `\n`.
struct Change<'a> {
    /// What stays before the edit on its first line.
    head: String,
    /// What the edit puts there.
    new: String,
    /// What stays after it on its last line, as it is in the document.
    rest: &'a str,
    /// The last line with its prefix, if all of its code stays and nothing comes before that.
    whole: Option<&'a str>,
    /// What the lines have to read as after the edit.
    code: String,
    /// Where the caret is in `code`.
    caret: usize,
}

/// What a line of the code has to have.
#[derive(Clone, Copy)]
struct Needs {
    /// As in [`Start`].
    markers: Option<usize>,
    /// Whether text needs the indent of the code.
    indent: bool,
    /// Whether the line needs all of its start even if it is blank.
    blank: bool,
}

/// What is on the line of byte `at` from there on, without the line break.
pub(super) fn rest_of_line(text: &str, at: usize) -> &str {
    &text[at..trim_break(text, line_end(text, at)).max(at)]
}

fn is_blank_code(code: &str) -> bool {
    code.trim_matches([' ', '\t']).is_empty()
}

impl<'a> Spot<'a> {
    /// Whether the piece is written as it is: code, HTML or source.
    pub(super) fn is_plain(self) -> bool {
        matches!(
            self.piece().kind,
            PieceKind::Code(_) | PieceKind::Html | PieceKind::Source
        )
    }

    /// Whether an edit of `range` is in code without any line, which gets its first one. Behind the closing fence, the
    /// caret is on a line that is there.
    pub(super) fn needs_line(self, range: &Range<usize>) -> bool {
        let content = self.piece().content.start as usize;
        self.has_no_line() && *range == (content..content)
    }

    /// Puts `new` and `after` in place of `range`, which is in the code or on its closing fence. The caret is between
    /// them.
    pub(super) fn write_code(self, range: ByteRange, new: &str, after: &str) -> Edited {
        with_longer_fences(self, self.with_starts(range, new, after))
    }

    /// The edit of [`Spot::write_code`] with the fences as they are.
    pub(super) fn with_starts(self, range: ByteRange, new: &str, after: &str) -> Edited {
        let (start, end) = (range.start as usize, range.end as usize);
        let line = line_start(self.text, start);
        let own = &self.text[line..start];
        let lines = self.code_lines(
            start..end,
            [new, after],
            &Start {
                own,
                markers: self.markers_on(line),
                needs_fence_indent: false,
            },
        );
        let rest = if self.needs_line(&(start..end)) {
            ""
        } else {
            rest_of_line(self.text, end)
        };
        let made = lines.text.strip_prefix(own);
        let kept = Kept {
            is_in_block: lines.is_row,
            ..Kept::default()
        };
        if let Some(made) = made.and_then(|made| made.strip_suffix(rest)) {
            return Edited {
                caret: (line + lines.caret) as u32,
                ..edited(range, made.to_owned(), kept)
            };
        }
        let old = &self.text[line..end + rest.len()];
        Edited {
            kept,
            ..changed(old, line, &lines.text, lines.caret)
        }
    }

    /// The lines of code that `range` is on, with the two texts of `new` in its place and the caret between these.
    /// `start` is what comes before that on the first of them.
    pub(super) fn code_lines(self, range: Range<usize>, new: [&str; 2], start: &Start) -> Lines {
        let needs_line = self.needs_line(&range);
        let change = self.change(range.clone(), new);
        let is_by_indent = self.piece().kind == PieceKind::Code(None);
        // Whether nothing but blank lines comes before the line in the piece.
        let content = self.piece().content.start as usize;
        let mut is_at_first = line_start(self.text, range.start) <= content;
        let count = change.code.split('\n').count();
        let prefix = if count > 1 || needs_line {
            self.piece().prefix(self.text)
        } else {
            String::new()
        };
        let mut out = Lines::default();
        let mut from = 0;
        let lines = change.code.split('\n').zip(change.new.split('\n'));
        for (index, (code, new)) in lines.enumerate() {
            let (is_first, is_last) = (index == 0, index + 1 == count);
            let end = range.end + change.rest.len();
            let (own, head) = if is_first && !needs_line {
                (start.own, change.head.as_str())
            } else if code.is_empty() && !is_last {
                (prefix.trim_end(), "")
            } else {
                (prefix.as_str(), "")
            };
            let needs = Needs {
                markers: start.markers.filter(|_| is_first),
                indent: start.needs_fence_indent || is_by_indent,
                blank: is_last && self.is_edge(is_at_first, own, end),
            };
            // The markers of an item stay.
            let whole = change.whole.filter(|_| is_last && needs.markers.is_none());
            // Further in than the first line was, it could go on with an item above the block.
            let is_first_line = is_first && is_at_first;
            let whole = whole.filter(|line| !is_first_line || !self.is_further_in(line, own));
            is_at_first &= is_blank_code(code);
            let spliced = [own, new, if is_last { change.rest } else { "" }].concat();
            let line = whole
                .filter(|line| self.reads_as(line, code, needs))
                .map(str::to_owned)
                .or_else(|| Some(spliced).filter(|line| self.reads_as(line, code, needs)))
                .unwrap_or_else(|| self.whole_line(own, head, code, needs));
            if (from..=from + code.len()).contains(&change.caret) {
                // What is typed right behind what stays has its place, also where the space of a `>` is a part of a tab.
                let typed = (change.caret - from).checked_sub(head.len());
                let typed = typed.and_then(|length| new.get(..length));
                let typed = typed.filter(|typed| is_first && !is_blank_code(typed));
                let after = if is_last { change.rest } else { "" };
                let is_behind = |_: &&str| {
                    let rest = line.strip_prefix(own);
                    rest.and_then(|rest| rest.strip_prefix(new)) == Some(after)
                };
                let place = typed.filter(is_behind).map_or_else(
                    || {
                        let walk = self.walk(&line, needs.markers);
                        walk.place_in_rest(change.caret - from)
                    },
                    |typed| own.len() + typed.len(),
                );
                out.caret = out.text.len() + place;
            }
            from += code.len() + 1;
            out.text.push_str(&line);
            // The line below code without lines is no code, so the new one gets a line break of its own.
            if !is_last || needs_line {
                out.text.push_str(self.ending.as_str());
            }
            out.is_row = needs.blank && is_by_indent && is_blank_code(code);
        }
        out
    }

    /// What the two texts of `new`, with the caret between them, make of the code in place of `range`.
    fn change(self, range: Range<usize>, new: [&str; 2]) -> Change<'a> {
        let line = line_start(self.text, range.start);
        let own = &self.text[line..range.start];
        let head = self.walk(own, self.markers_on(line)).rest(own);
        let [before, after] = new.map(|new| normalize(new, LineEnding::Lf));
        let caret = head.len() + before.len();
        let new = [&*before, &*after].concat();
        let mut code = [head.as_str(), &new].concat();
        let (mut rest, mut whole) = ("", None);
        if !self.needs_line(&range) {
            let line = line_start(self.text, range.end);
            let last = rest_of_line(self.text, line);
            rest = &last[range.end - line..];
            let walk = self.walk(last, self.markers_on(line));
            // Only at the start of a line is a part of a tab indent.
            if line + walk.bytes() == range.end && (code.is_empty() || code.ends_with('\n')) {
                code.push_str(&walk.rest(last));
                whole = Some(last);
            } else {
                code.push_str(rest);
            }
        }
        Change {
            head,
            new,
            rest,
            whole,
            code,
            caret,
        }
    }

    /// The column where the markers of items end on the line at byte `line`, if there are some.
    pub(super) fn markers_on(self, line: usize) -> Option<usize> {
        let piece = self.piece();
        if !piece.has_marker() || line >= piece.content.start as usize {
            return None;
        }
        let source = rest_of_line(self.text, line);
        let levels = || piece.levels.iter().copied();
        let mut walk = Walk::new(source);
        let is_opening = !Walk::new(source).levels(levels(), false);
        walk.levels(levels(), true);
        is_opening.then_some(walk.column())
    }

    /// Whether the line at byte `line`, the first one below a fence, is in the code: it has the quote marks around the
    /// fence, and nothing but blanks.
    pub(super) fn is_blank_line_of_code(self, line: usize) -> bool {
        let source = rest_of_line(self.text, line);
        let walk = self.line_of_code(source);
        walk.is_some_and(|walk| is_blank_code(&walk.rest(source)))
    }

    /// Where the code of `line` starts. `None` if the line would be out of the fenced block.
    pub(super) fn line_of_code(self, line: &str) -> Option<Walk<'_>> {
        let needs = Needs {
            markers: None,
            indent: false,
            blank: false,
        };
        self.code_start(line, needs)
    }

    /// Walks the quote marks and indents that `line` has. `markers` is as in [`Start`].
    fn walk(self, line: &str, markers: Option<usize>) -> Walk<'_> {
        let mut walk = Walk::new(line);
        match markers {
            Some(column) => walk.go_to_column(column),
            None => _ = walk.levels(self.piece().levels.iter().copied(), false),
        }
        walk.indent(self.piece().code_indent());
        walk
    }

    /// Whether a blank line would be out of the code without its indent, so that text typed there next would be too.
    /// That is the first or the last line of indented code, and the last one of a document in HTML without an end and
    /// in code without a closing fence. Right below that fence, a line with nothing on it is code as it is. The line
    /// starts with `own` and ends at byte `end`.
    fn is_edge(self, is_first: bool, own: &str, end: usize) -> bool {
        let piece = self.piece();
        let is_first = is_first && matches!(piece.place, Place::Only | Place::First);
        let is_last =
            matches!(piece.place, Place::Only | Place::Last) && end == piece.content.end as usize;
        match piece.kind {
            PieceKind::Code(None) => is_first || is_last,
            PieceKind::Code(Some(fence)) => {
                let is_below_fence = is_first && own.is_empty() && piece.quotes() == 0;
                !fence.closed && end == self.text.len() && !is_below_fence
            }
            PieceKind::Html => {
                is_last && end == self.text.len() && self.split.is_open_html(self.text, self.piece)
            }
            _ => false,
        }
    }

    /// Where the code of `line` starts. `None` if the line would be out of the block, or lacks what it `needs`.
    fn code_start(self, line: &str, needs: Needs) -> Option<Walk<'_>> {
        let piece = self.piece();
        let quote = piece
            .levels
            .iter()
            .rposition(|level| *level == Level::Quote);
        let (quotes, items) = piece.levels.split_at(quote.map_or(0, |last| last + 1));
        let mut walk = Walk::new(line);
        let has_items = match needs.markers {
            Some(column) => {
                walk.go_to_column(column);
                true
            }
            // Without its `>`, also a blank line ends the quote.
            None if !walk.levels(quotes.iter().copied(), false) => return None,
            None => walk.levels(items.iter().copied(), false),
        };
        let has_indent = walk.indent(piece.code_indent()) == piece.code_indent();
        let has_all = has_items && (has_indent || !needs.indent);
        let is_there = if is_blank_code(&walk.rest(line)) {
            // What is typed in no block goes right to the caret, which has no place inside of a tab.
            let is_row = piece.kind == PieceKind::Code(None);
            !needs.blank || has_all && !(is_row && walk.is_in_tab())
        } else {
            has_all
        };
        is_there.then_some(walk)
    }

    /// Whether a `>` around the piece has more spaces before it on `line` than on a line that starts with `own`. In
    /// fenced code that does not matter, since the fence comes first.
    fn is_further_in(self, line: &str, own: &str) -> bool {
        if matches!(self.piece().kind, PieceKind::Code(Some(_))) {
            return false;
        }
        let (mut line, mut own) = (Walk::new(line), Walk::new(own));
        self.piece().levels.iter().any(|level| {
            let indents = [&mut line, &mut own].map(|walk| {
                let indent = match level {
                    Level::Quote => walk.clone().indent(CODE_INDENT - 1),
                    Level::Item(_) => 0,
                };
                walk.levels([*level], false);
                indent
            });
            indents[0] > indents[1]
        })
    }

    /// Whether `line` is in the block with all it `needs`, and its code is `code`.
    fn reads_as(self, line: &str, code: &str, needs: Needs) -> bool {
        let walk = self.code_start(line, needs);
        walk.is_some_and(|walk| walk.rest(line) == code)
    }

    /// A line that starts with `own` and has the code `code`, with what it lacks of the prefix of the piece. `head` is
    /// the part of the code that is in `own`: behind that, nothing is lacking.
    fn whole_line(self, own: &str, head: &str, code: &str, needs: Needs) -> String {
        let start = if head.is_empty() {
            self.whole_start(own, code, needs)
        } else {
            own.to_owned()
        };
        start + &code[head.len()..]
    }

    /// `own`, the start of a line with `code` after it, with what it lacks of the prefix of the piece.
    fn whole_start(self, own: &str, code: &str, needs: Needs) -> String {
        let piece = self.piece();
        let mut walk = Walk::new(own);
        let mut line = own.to_owned();
        // The first space after a `>` belongs to it, so an indent needs one more.
        let indent = |line: &mut String, columns: usize| {
            if columns > 0 && line.ends_with('>') {
                line.push(' ');
            }
            line.push_str(&" ".repeat(columns));
        };
        if let Some(column) = needs.markers {
            walk.go_to_column(column);
        } else {
            for (index, level) in piece.levels.iter().enumerate() {
                let column = walk.column();
                let is_there = walk.levels([*level], false);
                match level {
                    Level::Item(item) => indent(&mut line, item.width + column - walk.column()),
                    Level::Quote if !is_there => line.push_str(&level_of(self, index)),
                    Level::Quote => {}
                }
            }
        }
        let columns = piece.code_indent();
        let has = walk.indent(columns);
        if walk.bytes() < own.len() {
            // On this line, a tab is wider than on its own.
            return walk.taken(own);
        }
        if code.is_empty() && !needs.blank {
            line.truncate(line.trim_end_matches(' ').len().max(own.len()));
        } else if !code.is_empty() || piece.kind == PieceKind::Code(None) {
            indent(&mut line, columns - has);
            if line.ends_with('>') && code.starts_with([' ', '\t']) {
                line.push(' ');
            }
        }
        line
    }
}

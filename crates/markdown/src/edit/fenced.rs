//! Changes in the code of a fenced block, as one replacement in the document. They are given as bytes of the code, so
//! their writer needs to know nothing of the quote marks, indents and line breaks of the block.

use std::ops::Range;

use nagira_core::newline::{LineEnding, normalize};
use nagira_core::{ByteRange, Replacement};

use super::{Edited, Kept, Spot, changed, push_apart};
use crate::front_matter;
use crate::indent::Walk;
use crate::pieces::{Fence, PieceKind, Place, closing_marks, line_end, trim_break};

/// Bytes of the code of a block, and what comes in their place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodeChange {
    /// The bytes that go.
    pub range: ByteRange,
    /// What comes in their place. Any line break in it is one.
    pub text: String,
}

/// The code of a closed fenced block that is one piece. Front matter is none.
#[derive(Clone, Debug)]
pub struct Fenced<'a> {
    at: Spot<'a>,
    code: Code,
    /// Where the closing fence is in the document, from the start of its line.
    end: usize,
}

/// Code without quote marks and indents.
#[derive(Clone, Debug, Default)]
struct Code {
    /// Its lines, with `\n` between them.
    text: String,
    lines: Vec<Line>,
}

/// Where a line of code is. There is always one, also in a block without any.
#[derive(Clone, Copy, Debug)]
struct Line {
    /// Its start in the code.
    code: usize,
    /// Its start in the document, before the quote marks and indents.
    start: usize,
    /// Where its code is in the document, behind a tab that is partly indent.
    source: usize,
    /// How many columns of that tab are code. They are spaces there.
    columns: usize,
}

impl Code {
    /// The code of a block whose closing fence is right below the other, at byte `start` of the document.
    fn without_line(start: usize) -> Self {
        let line = Line {
            code: 0,
            start,
            source: start,
            columns: 0,
        };
        Self {
            text: String::new(),
            lines: vec![line],
        }
    }

    /// The code of `lines`, which start at byte `start` of the document. `None` if one of them would not be in the block
    /// of `at`, or would close it.
    fn read(at: Spot<'_>, lines: &str, start: usize) -> Option<Self> {
        let piece = at.piece();
        let info = piece.language(at.text)?.start as usize;
        let before = &at.text[..info];
        let fence = &before[before.trim_end_matches(['`', '~']).len()..];
        let mut code = Self::default();
        let mut from = 0;
        loop {
            let below = line_end(lines, from);
            let line = &lines[from..trim_break(lines, below).max(from)];
            let walk = at.line_of_code(line)?;
            let mut levels = Walk::new(line);
            levels.levels(piece.levels.iter().copied(), false);
            if closing_marks(line, levels).is_some_and(|marks| marks.starts_with(fence)) {
                return None;
            }
            let columns = walk.columns_left();
            code.lines.push(Line {
                code: code.text.len(),
                start: start + from,
                source: start + from + walk.place_in_rest(columns),
                columns,
            });
            code.text.push_str(&walk.rest(line));
            if from + line.len() == below {
                return Some(code);
            }
            code.text.push('\n');
            from = below;
        }
    }

    /// The number of the line that byte `at` of the code is on.
    fn line_of(&self, at: usize) -> usize {
        self.lines.partition_point(|line| line.code <= at) - 1
    }

    /// The line that byte `at` of the code is on.
    fn line_at(&self, at: usize) -> Line {
        self.lines[self.line_of(at)]
    }

    fn is_line_start(&self, at: usize) -> bool {
        self.line_at(at).code == at
    }

    fn is_line_end(&self, at: usize) -> bool {
        self.text[at..].is_empty() || self.text[at..].starts_with('\n')
    }

    fn place(&self, at: usize) -> usize {
        let at = at.min(self.text.len());
        let line = self.line_at(at);
        match (at - line.code).checked_sub(line.columns) {
            Some(behind) => line.source + behind,
            None => line.source - 1,
        }
    }

    fn at(&self, caret: usize) -> usize {
        let line = self.lines.partition_point(|line| line.start <= caret);
        let number = line.saturating_sub(1);
        let line = self.lines[number];
        let next = self.lines.get(number + 1);
        let end = next.map_or(self.text.len(), |next| next.code - 1);
        match caret.checked_sub(line.source) {
            Some(behind) => (line.code + line.columns + behind).min(end),
            None => line.code,
        }
    }
}

impl<'a> Fenced<'a> {
    /// The block at `at`. `None` if it is no closed fenced code, or is cut into several pieces.
    #[must_use]
    pub fn new(at: Spot<'a>) -> Option<Self> {
        let piece = at.piece();
        let is_closed = matches!(
            piece.kind,
            PieceKind::Code(Some(Fence { closed: true, .. }))
        );
        if !is_closed || piece.place != Place::Only {
            return None;
        }
        let content = piece.content.start as usize..piece.content.end as usize;
        let (code, end) = if at.has_no_line() {
            (Code::without_line(content.end), content.end)
        } else {
            let code = Code::read(at, &at.text[content.clone()], content.start)?;
            (code, line_end(at.text, content.end))
        };
        Some(Self { at, code, end })
    }

    /// The code as Read mode has it: without quote marks and indents, with `\n` for each line break and none after the
    /// last line. Only a blank line can have other blanks there (known issue 77).
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code.text
    }

    /// Where byte `at` of the code is in the document. The columns of a tab that is partly indent are before it.
    #[must_use]
    pub fn place(&self, at: u32) -> u32 {
        self.code.place(at as usize) as u32
    }

    /// The byte of the code at `caret`, or the nearest one.
    #[must_use]
    pub fn at(&self, caret: u32) -> u32 {
        self.code.at(caret as usize) as u32
    }

    /// `changes`, in order and apart from each other, as one edit. The caret goes to byte `caret` of the new code.
    /// `None` if a line would not read as it should, or would close the block or the front matter that the document
    /// starts like.
    #[must_use]
    pub fn write(&self, changes: &[CodeChange], caret: u32) -> Option<Edited> {
        let (changes, wanted) = self.joined(changes)?;
        let text = self.at.text;
        let mut whole: Option<Replacement> = None;
        for change in self.by_lines(&changes) {
            let next = self.replacement(change);
            let Some(made) = &mut whole else {
                whole = Some(next);
                continue;
            };
            let between = text.get(made.range.end as usize..next.range.start as usize)?;
            push_apart(&mut made.text, between);
            push_apart(&mut made.text, &next.text);
            made.range = ByteRange::new(made.range.start, next.range.end);
        }
        let Some(made) = whole else {
            return Some(Edited::moved(self.code.place(caret as usize)));
        };
        let caret = self.caret_after(&made, &wanted, caret as usize)?;
        Some(Edited {
            made,
            caret,
            kept: Kept::default(),
        })
    }

    /// Where byte `caret` of the code is after `made`. `None` if the block does not have the code `wanted` then.
    fn caret_after(&self, made: &Replacement, wanted: &str, caret: usize) -> Option<u32> {
        let text = self.at.text;
        let apart = made.clone().apart(text);
        if self.at.split.has_open_front() && front_matter(&apart.apply(text)?).is_some() {
            return None;
        }
        let start = self.code.lines[0].start;
        let lines = [
            &text[start..apart.range.start as usize],
            &apart.text,
            &text[apart.range.end as usize..self.end],
        ]
        .concat();
        // A blank line that ends in LF can be below the fence now, and `apart` makes a CRLF of the CR there.
        let first = usize::from(text[..start].ends_with('\r') && lines.starts_with('\n'));
        let lines = &lines[first..trim_break(&lines, lines.len())];
        let code = Code::read(self.at, lines, start + first)?;
        let place = code.place(caret) as u32;
        // The caret of an edit is where it is without what `apart` adds: a part of a line break on each side at most.
        let is_place = |caret: &u32| made.clone().apart_at(text, *caret).1 == place;
        let mut carets = place.saturating_sub(2)..=place;
        carets.find(is_place).filter(|_| code.text == wanted)
    }

    /// The changes with those as one that touch, and the code after them. `None` if they are not in order, or not in
    /// the code.
    fn joined(&self, changes: &[CodeChange]) -> Option<(Vec<CodeChange>, String)> {
        let code = self.code();
        let mut joined: Vec<CodeChange> = Vec::new();
        let (mut wanted, mut from) = (String::new(), 0);
        for CodeChange { range, text } in changes {
            let (start, end) = (range.start as usize, range.end as usize);
            wanted.push_str(code.get(from..start)?);
            code.get(start..end)?;
            let text = normalize(text, LineEnding::Lf);
            wanted.push_str(&text);
            from = end;
            match joined.last_mut() {
                Some(last) if last.range.end == range.start => {
                    last.range = ByteRange::new(last.range.start, range.end);
                    last.text.push_str(&text);
                }
                _ => joined.push(CodeChange {
                    range: *range,
                    text,
                }),
            }
        }
        wanted.push_str(&code[from..]);
        Some((joined, wanted))
    }

    /// The changes without what stays the same, and with those as one that write on the same line.
    fn by_lines(&self, changes: &[CodeChange]) -> Vec<CodeChange> {
        let mut apart: Vec<CodeChange> = Vec::new();
        for next in changes.iter().filter_map(|change| self.trimmed(change)) {
            match apart.last_mut() {
                Some(last) if self.is_on_line_of(last, &next) => {
                    let between = last.range.end as usize..next.range.start as usize;
                    last.text.extend([&self.code()[between], &next.text]);
                    last.range = ByteRange::new(last.range.start, next.range.end);
                }
                _ => apart.push(next),
            }
        }
        apart
    }

    /// `change` without what stays the same at its ends. `None` if that is all of it.
    fn trimmed(&self, change: &CodeChange) -> Option<CodeChange> {
        let old = &self.code()[change.range.start as usize..change.range.end as usize];
        let made = changed(old, change.range.start as usize, &change.text, 0).made;
        let Replacement {
            mut range,
            mut text,
        } = made;
        // `changed` leaves a line break at the end in, since that can be a part of a CRLF. Here it never is.
        let gone = &self.code()[range.start as usize..range.end as usize];
        if gone.ends_with('\n') && text.ends_with('\n') {
            range = ByteRange::new(range.start, range.end - 1);
            text.pop();
        }
        (!range.is_empty() || !text.is_empty()).then_some(CodeChange { range, text })
    }

    /// Whether `next` starts on the line that `last` writes.
    fn is_on_line_of(&self, last: &CodeChange, next: &CodeChange) -> bool {
        let lines = [last.range.end, next.range.start].map(|at| self.code.line_of(at as usize));
        lines[0] == lines[1] && !self.is_above_line(last) && self.whole_lines(next).is_none()
    }

    /// Whether `change` only takes or puts lines above the one it ends on.
    fn is_above_line(&self, change: &CodeChange) -> bool {
        let is_new = change.range.is_empty() && change.text.ends_with('\n');
        is_new && self.code.is_line_start(change.range.end as usize)
            || self.whole_lines(change).is_some()
    }

    /// The bytes of the document that go if `change` takes nothing but whole lines. They go with their own starts and
    /// line breaks, so that the lines around them keep theirs.
    fn whole_lines(&self, change: &CodeChange) -> Option<Range<usize>> {
        let ends = [change.range.start, change.range.end].map(|at| at as usize);
        let [first, last] = ends.map(|at| self.code.line_of(at));
        if first == last || !change.text.is_empty() {
            return None;
        }
        let [first, last] = [first, last].map(|line| self.code.lines[line].start);
        if ends.iter().all(|&at| self.code.is_line_start(at)) {
            Some(first..last)
        } else if ends.iter().all(|&at| self.code.is_line_end(at)) {
            Some(line_end(self.at.text, first)..line_end(self.at.text, last))
        } else {
            None
        }
    }

    /// What `change` does to the document.
    fn replacement(&self, change: CodeChange) -> Replacement {
        if let Some(lines) = self.whole_lines(&change) {
            return Replacement {
                range: ByteRange::new(lines.start as u32, lines.end as u32),
                text: String::new(),
            };
        }
        let keeps_tab = self.is_above_line(&change);
        let CodeChange { range, mut text } = change;
        let (start, end) = (range.start as usize, range.end as usize);
        let mut place = self.code.place(end);
        // With other text before it or in it, a tab that is partly indent would have another width.
        let line = self.code.line_at(start);
        if start < line.code + line.columns {
            text.insert_str(0, &" ".repeat(start - line.code));
        }
        let line = self.code.line_at(end);
        let columns = (line.code + line.columns).saturating_sub(end);
        if columns > 0 && !keeps_tab {
            text.push_str(&" ".repeat(columns));
            place = line.source;
        }
        let range = ByteRange::new(self.code.place(start) as u32, place as u32);
        self.at.with_starts(range, &text, "").made
    }
}

#[cfg(test)]
mod tests;

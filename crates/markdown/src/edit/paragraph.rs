//! Edits of a paragraph or heading: which characters it has to show after one, and the first way of
//! writing them that shows them so.

use std::borrow::Cow;
use std::ops::Range;

use nagira_core::newline::is_break;
use nagira_core::{ByteRange, Replacement};

use super::shown::{FORMATS, MarkKind, Marks, Reading, Shown, read};
use super::{Edited, Formats, Kept, Spot, typed};
use crate::pieces::{Definitions, Piece, line_end, trim_break};

mod ways;

use ways::{Change, Written};

/// A character that a paragraph has to show after an edit.
#[derive(Clone, Debug)]
pub(super) struct Wanted<'a> {
    /// What to write for it.
    pub source: Cow<'a, str>,
    /// What it shows.
    pub text: Cow<'a, str>,
    /// The marks of its formats.
    pub formats: [Option<&'static str>; FORMATS],
    /// The inline code it is in, as an index of the marks before the edit.
    pub code: Option<usize>,
    /// The link it is in.
    pub link: Option<usize>,
    /// Whether the edit puts it in.
    pub is_new: bool,
}

impl Wanted<'_> {
    /// Whether it is a space or line break outside inline code. It can have any format.
    pub fn is_gap(&self) -> bool {
        self.code.is_none() && matches!(self.text.as_ref(), "" | " " | "\n")
    }

    fn is_space(&self) -> bool {
        self.code.is_none() && self.source == " "
    }
}

/// A paragraph or heading to edit. Places are in `source`, the lines of the piece.
pub(super) struct Paragraph<'a> {
    source: &'a str,
    /// Where `source` starts in the document.
    start: usize,
    piece: Piece,
    definitions: &'a Definitions,
    reading: Reading<'a>,
}

impl<'a> Paragraph<'a> {
    pub fn new(at: Spot<'a>) -> Self {
        let mut piece = at.split.pieces[at.piece].clone();
        let start = piece.range.start;
        let source = &at.text[start as usize..piece.range.end as usize];
        for range in [&mut piece.range, &mut piece.content] {
            *range = ByteRange::new(range.start - start, range.end - start);
        }
        let definitions = &at.split.definitions;
        Self {
            source,
            start: start as usize,
            reading: read(source, &piece, definitions),
            piece,
            definitions,
        }
    }

    /// Puts `new`, which has no line break, in place of `range`. `None` for a space that Markdown
    /// cannot hold here.
    pub fn insert(&self, range: ByteRange, new: &str, kept: &Kept) -> Option<Edited> {
        let gone = self.characters(range);
        if gone.is_empty() && new == " " && !self.can_hold_space(gone.start) {
            return None;
        }
        let formats = kept
            .formats
            .map_or_else(|| self.formats_for(&gone), Formats::marks);
        let (code, link) = self.code_and_link_for(&gone);
        let character = |source: String, text: String, is_new: bool| Wanted {
            source: source.into(),
            text: text.into(),
            formats,
            code,
            link,
            is_new,
        };
        let gap = |source: &str| -> Vec<Wanted<'a>> {
            gaps(source)
                .into_iter()
                .map(|(source, text)| character(source.to_owned(), text.to_owned(), false))
                .collect()
        };
        let mut wanted: Vec<_> = self.wanted(0..gone.start).collect();
        wanted.extend(gap(&kept.before));
        let first = wanted.len();
        wanted.extend(new.chars().map(|c| character(c.into(), c.into(), true)));
        let last = wanted.len();
        wanted.extend(gap(&kept.after));
        let rest = wanted.len();
        wanted.extend(self.wanted(gone.end..self.reading.shown.len()));
        let mut change = Change {
            gone,
            wanted,
            new: first..last,
            rest,
            caret: last,
        };
        change.format_spaces();
        let text = [&kept.before, new, &kept.after].concat();
        let caret = kept.before.len() + new.len();
        let place = (range.start as usize).saturating_sub(self.start);
        let written = self.best(&change, Some(place), &text, caret);
        Some(self.edited(&written, typed(Formats::from_marks(formats))))
    }

    /// Deletes the characters shown in `range`.
    pub fn delete(&self, range: ByteRange, kept: &Kept) -> Edited {
        let gone = self.characters(range);
        let shown = &self.reading.shown;
        let first = shown[gone.clone()]
            .iter()
            .find(|character| !self.is_space(character));
        let formats = first.map_or(kept.formats, |first| {
            Some(Formats::from_marks(self.marks_of(first)))
        });
        let settled = self.settle(gone.clone());
        let source = |range: Range<usize>| -> String {
            let sources = shown[range].iter().map(|c| &self.source[c.range.clone()]);
            sources.collect()
        };
        let kept = Kept {
            formats,
            before: source(settled.start..gone.start),
            after: source(gone.end..settled.end),
        };
        let before = self.wanted(0..settled.start);
        let after = self.wanted(settled.end..shown.len());
        let change = Change {
            wanted: before.chain(after).collect(),
            new: settled.start..settled.start,
            rest: settled.start,
            caret: settled.start,
            gone: settled,
        };
        if change.wanted.is_empty() {
            return self.edited(&self.emptied(), kept);
        }
        self.edited(&self.best(&change, None, "", 0), kept)
    }

    /// Puts text with line breaks in place of `range`, as it is. At a blank line in it, the marks
    /// around the place end and start again.
    pub fn insert_lines(&self, range: ByteRange, new: &str, kept: &Kept) -> Edited {
        let gone = self.characters(range);
        let (close, open) = self.marks_across(&gone);
        let mut text = kept.before.clone();
        let mut rest = new;
        while let Some(blank) = blank_lines(rest) {
            let (before, after) = (&rest[..blank.start], &rest[blank.end..]);
            text.push_str(before);
            text.push_str(&close);
            text.push_str(&rest[blank]);
            text.push_str(&open);
            rest = after;
        }
        text.push_str(rest);
        let caret = text.len();
        text.push_str(&kept.after);
        let place = self.places(&gone)[0];
        let written = self.plain(&gone, place, true, &text, caret);
        self.edited(&written, Kept::default())
    }

    /// The closing and the opening marks that a break in place of `gone` needs: those of everything
    /// with text on both sides of it.
    pub fn marks_across(&self, gone: &Range<usize>) -> (String, String) {
        let shown = &self.reading.shown;
        let (Some(left), Some(right)) = (
            gone.start.checked_sub(1).map(|at| &shown[at]),
            shown.get(gone.end),
        ) else {
            return Default::default();
        };
        let across = self
            .reading
            .marks
            .iter()
            .filter(|marks| marks.hold(&left.range) && marks.hold(&right.range));
        let (mut close, mut open) = (String::new(), String::new());
        for marks in across {
            close.insert_str(0, &self.source[marks.close.clone()]);
            open.push_str(&self.source[marks.open.clone()]);
        }
        (close, open)
    }

    /// Which characters `range` touches. An empty range is after the characters before it.
    fn characters(&self, range: ByteRange) -> Range<usize> {
        let shown = &self.reading.shown;
        let start = (range.start as usize).saturating_sub(self.start);
        let end = (range.end as usize).saturating_sub(self.start);
        let first = shown.partition_point(|character| character.range.end <= start);
        if start == end {
            return first..first;
        }
        let last = shown.partition_point(|character| character.range.start < end);
        first..last.max(first)
    }

    /// Whether a space at character `at` can be told from the syntax: not at the start of a line, nor
    /// as the second one before a line break.
    fn can_hold_space(&self, at: usize) -> bool {
        let shown = &self.reading.shown;
        let Some(before) = at.checked_sub(1).map(|at| &shown[at]) else {
            return false;
        };
        let ends_line = shown.get(at).is_some_and(|after| self.is_line_break(after));
        let is_second = ends_line && self.is_space(before);
        !self.is_line_break(before) && !is_second
    }

    fn is_space(&self, character: &Shown<'_>) -> bool {
        character.code.is_none() && &self.source[character.range.clone()] == " "
    }

    fn is_line_break(&self, character: &Shown<'_>) -> bool {
        self.source[character.range.clone()].contains(is_break)
    }

    /// Widens `gone` by the spaces and line breaks that would be left where Markdown cannot hold them.
    fn settle(&self, mut gone: Range<usize>) -> Range<usize> {
        let shown = &self.reading.shown;
        let is_break = |at: usize| self.is_line_break(&shown[at]);
        let is_space = |at: usize| self.is_space(&shown[at]);
        loop {
            let starts_line = gone.start == 0 || is_break(gone.start - 1);
            let ends = gone.end == shown.len();
            let ends_line = ends || is_break(gone.end);
            if starts_line
                && !ends
                && (is_space(gone.end) || (gone.start == 0 && is_break(gone.end)))
            {
                gone.end += 1;
                continue;
            }
            let is_second_space =
                gone.start > 1 && !ends && is_space(gone.start - 1) && is_space(gone.start - 2);
            if gone.start == 0 || !ends_line || !(starts_line || is_second_space) {
                return gone;
            }
            gone.start -= 1;
        }
    }

    /// The marks of the formats of `character`.
    fn marks_of(&self, character: &Shown<'_>) -> [Option<&'static str>; FORMATS] {
        character
            .formats
            .map(|marks| marks.and_then(|marks| self.mark(&self.reading.marks[marks])))
    }

    fn mark(&self, marks: &Marks) -> Option<&'static str> {
        ["**", "__", "*", "_", "~~", "~"]
            .into_iter()
            .find(|mark| self.source[marks.open.clone()] == **mark)
    }

    /// The format of text in place of `gone`: that of the first character there, or of the one before,
    /// or at the start of a line of the one after. After a link, only what is around all of it.
    fn formats_for(&self, gone: &Range<usize>) -> [Option<&'static str>; FORMATS] {
        let shown = &self.reading.shown;
        let before = gone.start.checked_sub(1).map(|at| &shown[at]);
        let after = shown.get(gone.end);
        if !gone.is_empty() {
            return self.marks_of(&shown[gone.start]);
        }
        let Some(before) = before.filter(|before| !self.is_line_break(before)) else {
            return after.map_or([None; FORMATS], |after| match after.link {
                Some(link) => self.marks_around(link),
                None => self.marks_of(after),
            });
        };
        match before.link {
            Some(link) if after.and_then(|after| after.link) != Some(link) => {
                self.marks_around(link)
            }
            _ => self.marks_of(before),
        }
    }

    /// The marks of the formats that are around all of `link`.
    fn marks_around(&self, link: usize) -> [Option<&'static str>; FORMATS] {
        let whole = self.reading.marks[link].whole();
        [
            MarkKind::Strong,
            MarkKind::Emphasis,
            MarkKind::Strikethrough,
        ]
        .map(|kind| {
            let mut marks = self.reading.marks.iter().rev();
            let around = marks.find(|marks| marks.kind == kind && marks.hold(&whole))?;
            self.mark(around)
        })
    }

    /// The inline code and the link that text in place of `gone` is in: those of the text it takes the
    /// place of, or those with text on both sides.
    fn code_and_link_for(&self, gone: &Range<usize>) -> (Option<usize>, Option<usize>) {
        let shown = &self.reading.shown;
        if !gone.is_empty() {
            let first = &shown[gone.start];
            return (first.code, first.link);
        }
        let before = gone.start.checked_sub(1).map(|at| &shown[at]);
        let (Some(before), Some(after)) = (before, shown.get(gone.end)) else {
            return (None, None);
        };
        (
            before.code.filter(|_| before.code == after.code),
            before.link.filter(|_| before.link == after.link),
        )
    }

    fn wanted(&self, range: Range<usize>) -> impl Iterator<Item = Wanted<'a>> {
        self.reading.shown[range].iter().map(|character| Wanted {
            source: self.source[character.range.clone()].into(),
            text: character.text.clone(),
            formats: self.marks_of(character),
            code: character.code,
            link: character.link,
            is_new: false,
        })
    }

    /// The change from the paragraph to `written`: from the first byte that differs to the last.
    fn edited(&self, written: &Written, kept: Kept) -> Edited {
        let (old, new) = (self.source, written.source.as_str());
        let same = |a: char, b: char| a == b;
        let mut start: usize = old
            .chars()
            .zip(new.chars())
            .take_while(|&(a, b)| same(a, b))
            .map(|(a, _)| a.len_utf8())
            .sum();
        let mut end: usize = old[start..]
            .chars()
            .rev()
            .zip(new[start..].chars().rev())
            .take_while(|&(a, b)| same(a, b))
            .map(|(a, _)| a.len_utf8())
            .sum();
        // The two bytes of a CRLF change together.
        if old[..start].ends_with('\r') {
            start -= 1;
        }
        if old[old.len() - end..].starts_with('\n') {
            end -= 1;
        }
        let range = ByteRange::new(
            (self.start + start) as u32,
            (self.start + old.len() - end) as u32,
        );
        Edited {
            made: Replacement {
                range,
                text: new[start..new.len() - end].to_owned(),
            },
            caret: (self.start + written.caret) as u32,
            kept,
        }
    }
}

/// The spaces and line breaks of `source`, each with what it shows.
fn gaps(source: &str) -> Vec<(&str, &'static str)> {
    let Some(at) = source.find(is_break) else {
        return source
            .split_inclusive(' ')
            .map(|space| (space, " "))
            .collect();
    };
    let shown = if source[..at].ends_with("  ") || source[..at].ends_with('\\') {
        "\n"
    } else {
        " "
    };
    vec![(source, shown)]
}

/// The first blank lines in `text`, with the line breaks around them.
fn blank_lines(text: &str) -> Option<Range<usize>> {
    let mut start = None;
    let mut at = 0;
    while at < text.len() {
        let end = line_end(text, at);
        let line = &text[at..trim_break(text, end)];
        if super::is_blank(line) && at > 0 {
            start.get_or_insert(trim_break(text, at));
        } else if let Some(start) = start {
            let marks = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
            return Some(start..at + marks);
        }
        at = end;
    }
    None
}

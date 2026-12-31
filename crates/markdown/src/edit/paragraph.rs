//! Edits of a paragraph or heading: which characters it has to show after one, and the first way of
//! writing them that shows them so.

use std::borrow::Cow;
use std::ops::Range;

use nagira_core::ByteRange;
use nagira_core::newline::is_break;

use super::shown::{FORMATS, IMAGE, MarkKind, Marks, Reading, Shown, read};
use super::{Edited, Formats, Kept, Spot, apart_from_mark, changed, typed};
use crate::pieces::{Definitions, Piece, Split, line_end, trim_break};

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
    /// The inline code it is in, as an index of the marks before the edit. New code has the next one.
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

/// Where a paragraph is split, without the spaces and line breaks there.
#[derive(Clone, Debug)]
pub(super) struct Cut {
    /// What goes from the document.
    pub range: Range<usize>,
    /// The marks that end before the cut.
    pub close: String,
    /// The same marks, to start again after it.
    pub open: String,
    /// The spaces that go, before the caret and after it.
    pub spaces: (String, String),
    /// Whether nothing shows before it.
    pub is_at_start: bool,
    /// Whether nothing shows after it.
    pub is_at_end: bool,
    /// Whether it is inside inline code.
    pub is_in_code: bool,
    /// The characters that go.
    gone: Range<usize>,
}

/// A paragraph or heading to edit. Places are in `source`, the lines of the piece.
pub(super) struct Paragraph<'a> {
    pub source: &'a str,
    /// Where `source` starts in the document.
    pub start: usize,
    pub piece: Piece,
    pub definitions: &'a Definitions,
    pub reading: Reading<'a>,
}

impl<'a> Paragraph<'a> {
    pub fn new(at: Spot<'a>) -> Self {
        Self::of(at.text, at.split, at.piece)
    }

    /// The paragraph or heading that is piece `piece` of `text`.
    pub fn of(text: &'a str, split: &'a Split, piece: usize) -> Self {
        let mut piece = split.pieces[piece].clone();
        let start = piece.range.start;
        let source = &text[start as usize..piece.range.end as usize];
        for range in [&mut piece.range, &mut piece.content] {
            *range = ByteRange::new(range.start - start, range.end - start);
        }
        let mut paragraph = Self::from_source(source, piece, &split.definitions);
        paragraph.start = start as usize;
        paragraph
    }

    /// A paragraph that is not in the document. The ranges of `piece` are in `source`.
    pub fn from_source(source: &'a str, piece: Piece, definitions: &'a Definitions) -> Self {
        Self {
            source,
            start: 0,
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
        let is_code = kept.formats.and_then(|formats| formats.code);
        let code = match is_code {
            Some(true) => Some(self.code_beside(&gone)),
            Some(false) => None,
            None => code,
        };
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
        let units = units(new, code.is_some());
        wanted.extend(units.map(|(source, text)| character(source.into(), text.into(), true)));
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
        let text = [&kept.before, new, &kept.after].concat();
        let caret = kept.before.len() + new.len();
        let place = (range.start as usize).saturating_sub(self.start);
        let written = self.best_joined(&mut change, place, &text, caret);
        let formats = Formats {
            code: is_code,
            ..Formats::from_marks(formats)
        };
        Some(self.edited(&written, typed(formats)))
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
            ..Kept::default()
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

    /// Whether nothing shows without the characters in `range`: spaces alone cannot stay.
    pub fn is_all_in(&self, range: ByteRange) -> bool {
        self.settle(self.characters(range)).len() == self.reading.shown.len()
    }

    /// Puts text with line breaks in place of `range`, as it is. At a blank line in it, the marks
    /// around the place end and start again.
    pub fn insert_lines(&self, range: ByteRange, new: &str, kept: &Kept) -> Edited {
        let gone = self.characters(range);
        // The text goes right after the character before it, so into the marks around that one.
        let left = gone.start.checked_sub(1).map(|at| &self.reading.shown[at]);
        let around = |marks: &&Marks| left.is_some_and(|left| marks.hold(&left.range));
        let (close, open) = self.close_and_open(self.reading.marks.iter().filter(around));
        let mut text = kept.before.clone();
        let mut rest = new;
        while let Some(blank) = blank_lines(rest) {
            let (before, after) = (&rest[..blank.start], &rest[blank.end..]);
            text.push_str(&apart_from_mark(before, &close));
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
    fn marks_across(&self, gone: &Range<usize>) -> (String, String) {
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
        self.close_and_open(across)
    }

    /// What ends `marks`, and what starts them again.
    fn close_and_open<'m>(&self, marks: impl Iterator<Item = &'m Marks>) -> (String, String) {
        let (mut close, mut open) = (String::new(), String::new());
        for marks in marks {
            close.insert_str(0, &self.source[marks.close.clone()]);
            open.push_str(&self.source[marks.open.clone()]);
        }
        (close, open)
    }

    /// Where the line breaks start in the document, in order: a `\` there can be one. The text of an image has them too.
    pub fn breaks(&self) -> Vec<usize> {
        let mut breaks = Vec::new();
        for shown in &self.reading.shown {
            let start = self.start + shown.range.start;
            if self.is_line_break(shown) {
                breaks.push(start);
            }
            let source = &self.source[shown.range.clone()];
            let Some(link) = source.strip_prefix('!').filter(|_| shown.text == IMAGE) else {
                continue;
            };
            // Without its `!`, an image is a link with the same text.
            let mut piece = self.piece.clone();
            piece.range = ByteRange::new(0, link.len() as u32);
            piece.content = piece.range;
            let link = Self::from_source(link, piece, self.definitions);
            let inside = link.reading.shown.iter();
            let inside = inside.filter(|shown| link.is_line_break(shown));
            breaks.extend(inside.map(|shown| start + 1 + shown.range.start));
        }
        breaks
    }

    /// Which characters `range` touches. An empty range is after the characters before it.
    pub fn characters(&self, range: ByteRange) -> Range<usize> {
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
        // More spaces than a hard break needs are before it, and not seen.
        let mut below = shown[at..].iter().skip_while(|after| after.text.is_empty());
        let ends_line = below.next().is_some_and(|after| self.is_line_break(after));
        let is_second = ends_line && self.is_space(before);
        !self.is_line_break(before) && !is_second
    }

    fn is_space(&self, character: &Shown<'_>) -> bool {
        character.code.is_none() && &self.source[character.range.clone()] == " "
    }

    /// Whether it is a line break. The text of an image can have one too, which does not make it one.
    fn is_line_break(&self, character: &Shown<'_>) -> bool {
        character.text != IMAGE && self.source[character.range.clone()].contains(is_break)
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

    /// The mark of a format, before its text.
    pub fn mark(&self, marks: &Marks) -> Option<&'static str> {
        ["**", "__", "*", "_", "~~", "~"]
            .into_iter()
            .find(|mark| self.source[marks.open.clone()] == **mark)
    }

    /// The formats of text typed at the caret in the empty `range`.
    pub fn formats_typed(&self, range: ByteRange) -> Formats {
        let gone = self.characters(range);
        Formats {
            code: Some(self.code_and_link_for(&gone).0.is_some()),
            ..Formats::from_marks(self.formats_for(&gone))
        }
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

    /// The inline code that code in place of `gone` belongs to: what it takes the place of or is beside. Without
    /// any it is new, with the index after the last marks.
    fn code_beside(&self, gone: &Range<usize>) -> usize {
        let shown = &self.reading.shown;
        let before = gone.start.checked_sub(1);
        let beside = [Some(gone.start), before, Some(gone.end)];
        let mut codes = beside.into_iter().flatten();
        codes
            .find_map(|at| shown.get(at)?.code)
            .unwrap_or(self.reading.marks.len())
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

    /// The change from the paragraph to `written`.
    fn edited(&self, written: &Written, kept: Kept) -> Edited {
        Edited {
            kept,
            ..changed(self.source, self.start, &written.source, written.caret)
        }
    }

    /// Where the paragraph is split when a line break comes at byte `caret` of the document.
    pub fn cut(&self, caret: usize) -> Cut {
        let shown = &self.reading.shown;
        let is_gap = |at: usize| {
            shown[at].code.is_none() && matches!(shown[at].text.as_ref(), "" | " " | "\n")
        };
        let mut gone = self.characters(ByteRange::new(caret as u32, caret as u32));
        let at = gone.clone();
        while gone.start > 0 && is_gap(gone.start - 1) {
            gone.start -= 1;
        }
        while gone.end < shown.len() && is_gap(gone.end) {
            gone.end += 1;
        }
        let content = self.piece.content;
        let left = gone.start.checked_sub(1).map(|at| &shown[at]);
        let right = shown.get(gone.end);
        let marks = &self.reading.marks;
        // Marks that are only around text on one side stay with it.
        let start = left.map_or(content.start as usize, |left| {
            let own = marks.iter().filter(|marks| {
                marks.hold(&left.range) && !right.is_some_and(|right| marks.hold(&right.range))
            });
            own.fold(left.range.end, |end, marks| end.max(marks.close.end))
        });
        let end = right.map_or(content.end as usize, |right| {
            let own = marks.iter().filter(|marks| {
                marks.hold(&right.range) && !left.is_some_and(|left| marks.hold(&left.range))
            });
            own.fold(right.range.start, |start, marks| {
                start.min(marks.open.start)
            })
        });
        let (close, open) = self.marks_across(&gone);
        let spaces = |range: Range<usize>| {
            let texts = shown[range].iter().filter(|shown| !shown.text.is_empty());
            " ".repeat(texts.count())
        };
        Cut {
            spaces: (spaces(gone.start..at.start), spaces(at.end..gone.end)),
            range: self.start + start..self.start + end,
            close,
            open,
            is_at_start: left.is_none(),
            is_at_end: right.is_none(),
            is_in_code: self
                .code_and_link_for(&(gone.start..gone.start))
                .0
                .is_some(),
            gone,
        }
    }

    /// Puts a hard line break, written as `source`, at `cut`.
    pub fn insert_break(&self, cut: &Cut, source: &str) -> Edited {
        let gone = cut.gone.clone();
        let (code, link) = self.code_and_link_for(&(gone.start..gone.start));
        let mut wanted: Vec<_> = self.wanted(0..gone.start).collect();
        let at = wanted.len();
        wanted.push(Wanted {
            source: source.to_owned().into(),
            text: "\n".into(),
            formats: [None; FORMATS],
            code,
            link,
            is_new: true,
        });
        wanted.extend(self.wanted(gone.end..self.reading.shown.len()));
        let change = Change {
            gone,
            wanted,
            new: at..at + 1,
            rest: at + 1,
            caret: at + 1,
        };
        self.edited(
            &self.best(&change, None, source, source.len()),
            Kept::default(),
        )
    }
}

/// The characters of `new`, each with what it shows. Two backslashes show one, but not in code.
fn units(new: &str, is_code: bool) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = new;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let is_pair = !is_code && rest.starts_with("\\\\");
        let length = first.len_utf8() * if is_pair { 2 } else { 1 };
        let (unit, after) = rest.split_at(length);
        rest = after;
        Some((unit, &unit[..first.len_utf8()]))
    })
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
pub(super) fn blank_lines(text: &str) -> Option<Range<usize>> {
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

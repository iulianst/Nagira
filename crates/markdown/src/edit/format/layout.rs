//! Writes the marks of one format around other characters than before. No other mark moves, so the marks of
//! this format are split where they would cross another.

use std::borrow::Cow;
use std::ops::Range;

use crate::edit::paragraph::Paragraph;
use crate::edit::shown::{IMAGE, MarkKind, Marks, Shown, read};
use crate::indent::Walk;
use crate::pieces::{Piece, line_end, line_start, split};

/// The mark of the format around each character, or that it gets.
pub(super) type Wanted = Vec<Option<&'static str>>;

/// Where the marks go when a link is formatted whole.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Links {
    /// Around the link.
    Around,
    /// Inside it, around its text.
    Inside,
}

/// A pair of marks with the characters between them.
pub(super) struct Span {
    pub marks: Marks,
    /// The characters.
    pub held: Range<usize>,
    /// The same without the gaps at the edges.
    text: Range<usize>,
}

/// A paragraph written in another way.
pub(super) struct Written {
    pub source: String,
    /// Where each character is in it.
    pub places: Vec<Range<usize>>,
}

/// The marks of a paragraph, for changing those of one format.
pub(super) struct Layout<'a> {
    pub paragraph: Paragraph<'a>,
    pub kind: MarkKind,
    pub spans: Vec<Span>,
}

/// A change of the source: what goes, and what comes there.
type Change<'a> = (Range<usize>, Cow<'a, str>);

impl<'a> Layout<'a> {
    pub fn new(paragraph: Paragraph<'a>, kind: MarkKind) -> Self {
        let mut layout = Self {
            spans: Vec::new(),
            paragraph,
            kind,
        };
        let marks = layout.paragraph.reading.marks.iter();
        layout.spans = marks
            .map(|marks| {
                let held = layout.characters_in(marks.open.end..marks.close.start);
                Span {
                    marks: marks.clone(),
                    text: layout.without_gaps(held.clone()),
                    held,
                }
            })
            .collect();
        layout
    }

    /// The characters whose source is in `range`.
    pub fn characters_in(&self, range: Range<usize>) -> Range<usize> {
        let shown = &self.paragraph.reading.shown;
        let first = shown.partition_point(|character| character.range.start < range.start);
        let last = shown.partition_point(|character| character.range.end <= range.end);
        first..last.max(first)
    }

    /// Whether the character is no text: a space or line break, or an image.
    pub fn is_blank(&self, at: usize) -> bool {
        matches!(
            self.paragraph.reading.shown[at].text.as_ref(),
            "" | " " | "\n" | IMAGE
        )
    }

    /// Whether the character can be left out of the marks at their edge. A space in inline code cannot: the
    /// marks go around all of the code.
    fn is_gap(&self, at: usize) -> bool {
        self.is_blank(at) && self.paragraph.reading.shown[at].code.is_none()
    }

    fn without_gaps(&self, range: Range<usize>) -> Range<usize> {
        let first = range.clone().find(|&at| !self.is_gap(at));
        let last = range.clone().rfind(|&at| !self.is_gap(at));
        match (first, last) {
            (Some(first), Some(last)) => first..last + 1,
            _ => range.start..range.start,
        }
    }

    /// The marks of the format around each character. Of marks inside others of the same kind, the outer
    /// ones count.
    pub fn wanted_before(&self) -> Wanted {
        let mut wanted = vec![None; self.paragraph.reading.shown.len()];
        for span in self.outer() {
            wanted[span.held.clone()].fill(self.paragraph.mark(&span.marks));
        }
        wanted
    }

    /// The marks of the format that are not inside others of the same kind.
    fn outer(&self) -> impl Iterator<Item = &Span> {
        let own = self
            .spans
            .iter()
            .filter(|span| span.marks.kind == self.kind);
        own.scan(0, |end, span| {
            let is_outer = span.marks.close.end > *end;
            *end = (*end).max(span.marks.close.end);
            Some(is_outer.then_some(span))
        })
        .flatten()
    }

    /// Whether `run`, which has `mark`, already has marks of its own.
    pub fn is_as_before(&self, run: &Range<usize>, mark: &str) -> bool {
        let text = self.without_gaps(run.clone());
        self.outer().any(|span| self.is_run_of(span, &text, mark))
    }

    fn is_run_of(&self, span: &Span, text: &Range<usize>, mark: &str) -> bool {
        span.text == *text && self.paragraph.mark(&span.marks) == Some(mark)
    }

    /// Writes the format around the characters that have a mark in `wanted`. `None` if it does not read that
    /// way, or if anything else reads differently.
    pub fn write(&self, wanted: &Wanted, links: Links) -> Option<Written> {
        let mut runs: Vec<_> = runs(wanted)
            .into_iter()
            .map(|(run, mark)| (self.without_gaps(run), mark))
            .collect();
        runs.retain(|(run, _)| !run.is_empty());
        let mut changes: Vec<Change<'_>> = Vec::new();
        let mut kept = Vec::new();
        for span in self.outer() {
            let at = runs.partition_point(|(run, _)| run.end <= span.text.start);
            let found = runs.get(at);
            if found.is_some_and(|(run, mark)| self.is_run_of(span, run, mark)) {
                kept.push(at);
                continue;
            }
            // The marks inside these go with them.
            let whole = span.marks.whole();
            for inner in self.spans.iter().map(|span| &span.marks) {
                if inner.kind == self.kind
                    && whole.start <= inner.open.start
                    && inner.close.end <= whole.end
                {
                    changes.push((inner.open.clone(), "".into()));
                    changes.push((inner.close.clone(), "".into()));
                }
            }
        }
        let mut has = vec![false; wanted.len()];
        for (at, (run, mark)) in runs.into_iter().enumerate() {
            has[run.clone()].fill(true);
            if kept.binary_search(&at).is_ok() {
                continue;
            }
            for part in self.parts(run, links) {
                let (open, close) = self.edges(&part, links);
                changes.push((open..open, mark.into()));
                changes.push((close..close, mark.into()));
            }
        }
        let source = self.apply(changes);
        let places = self.read_again(&source, &has)?;
        Some(Written { source, places })
    }

    /// Cuts `run` where it would cross other marks.
    fn parts(&self, run: Range<usize>, links: Links) -> Vec<Range<usize>> {
        let mut parts = vec![run];
        for span in self
            .spans
            .iter()
            .filter(|span| span.marks.kind != self.kind)
        {
            let held = &span.text;
            let goes_inside = goes_inside(span, links);
            let crosses = |part: &Range<usize>| {
                let apart = held.end <= part.start || part.end <= held.start;
                let is_inside = held.start <= part.start && part.end <= held.end;
                let is_around = part.start <= held.start && held.end <= part.end;
                !apart && !is_inside && (goes_inside || !is_around)
            };
            if held.is_empty() || !parts.iter().any(crosses) {
                continue;
            }
            parts = parts
                .into_iter()
                .flat_map(|part| {
                    if !crosses(&part) {
                        return vec![part];
                    }
                    let (start, end) = (held.start.max(part.start), held.end.min(part.end));
                    vec![part.start..start, start..end, end..part.end]
                })
                .map(|part| self.without_gaps(part))
                .filter(|part| !part.is_empty())
                .collect();
        }
        parts
    }

    /// Where the marks around the characters `part` go: around the other marks that hold nothing else.
    fn edges(&self, part: &Range<usize>, links: Links) -> (usize, usize) {
        let shown = &self.paragraph.reading.shown;
        let mut open = shown[part.start].range.start;
        let mut close = shown[part.end - 1].range.end;
        for span in &self.spans {
            let held = &span.text;
            let is_around = !held.is_empty() && part.start <= held.start && held.end <= part.end;
            if span.marks.kind == self.kind || !is_around || goes_inside(span, links) {
                continue;
            }
            if held.start == part.start {
                open = open.min(span.marks.open.start);
            }
            if held.end == part.end {
                close = close.max(span.marks.close.end);
            }
        }
        (open, close)
    }

    fn apply(&self, mut changes: Vec<Change<'_>>) -> String {
        // At one place, marks that close come before those that open, as they were added.
        changes.sort_by_key(|(range, _)| (range.start, range.end));
        let source = self.paragraph.source;
        let mut out = String::with_capacity(source.len() + 4 * changes.len());
        let mut at = 0;
        for (range, new) in changes {
            out.push_str(&source[at..range.start]);
            out.push_str(&new);
            at = range.end;
        }
        out + &source[at..]
    }

    /// Where the characters are in `source`, if it shows the same ones with the same marks around them, but
    /// for the marks of this format, which are around those in `has`.
    fn read_again(&self, source: &str, has: &[bool]) -> Option<Vec<Range<usize>>> {
        let paragraph = &self.paragraph;
        let piece = paragraph.piece_in(source);
        let after = read(source, &piece, paragraph.definitions);
        let before = &paragraph.reading;
        let kinds = [
            MarkKind::Strong,
            MarkKind::Emphasis,
            MarkKind::Strikethrough,
        ];
        let is_same = |at: usize| {
            let (is, was) = (&after.shown[at], &before.shown[at]);
            let formats = kinds.iter().enumerate().all(|(index, kind)| {
                let expected = if *kind == self.kind {
                    has[at]
                } else {
                    was.formats[index].is_some()
                };
                self.is_gap(at) || is.formats[index].is_some() == expected
            });
            // Two links side by side must not become one, nor one two.
            let joins = |shown: &[Shown<'_>]| {
                let last = at.checked_sub(1).map(|last| &shown[last]);
                last.map(|last| (last.link == shown[at].link, last.code == shown[at].code))
            };
            is.text == was.text
                && formats
                && is.link.is_some() == was.link.is_some()
                && is.code.is_some() == was.code.is_some()
                && joins(&after.shown) == joins(&before.shown)
        };
        let fits = after.shown.len() == before.shown.len()
            && after.html.len() == before.html.len()
            && (0..before.shown.len()).all(is_same)
            && self.is_same_block(source);
        fits.then(|| after.shown.into_iter().map(|shown| shown.range).collect())
    }

    /// Whether `source` is still a block of the same kind, with all of its text.
    fn is_same_block(&self, source: &str) -> bool {
        let piece = self.paragraph.piece_in(source);
        let text = alone(source, &piece);
        let words = |text: &str| text.trim_end().to_owned();
        let alone = split(&text);
        let [block] = alone.pieces.as_slice() else {
            return false;
        };
        block.kind == piece.kind
            && words(&block.unprefixed(&text)) == words(&piece.unprefixed(source))
    }
}

/// The lines of `piece` without the quotes and items around it. They start with a line break, so that they
/// are not read as front matter.
fn alone(source: &str, piece: &Piece) -> String {
    let content = piece.content.start as usize;
    let first = line_start(source, content);
    let mut walk = Walk::new(&source[first..content]);
    walk.levels(piece.levels.iter().copied(), piece.has_marker());
    let mut out = "\n".to_owned();
    let mut line = first + walk.bytes();
    while line < source.len() {
        let end = line_end(source, line);
        out.push_str(&source[line..end]);
        line = end;
        if line < source.len() {
            line += piece.line_prefix(source, line);
        }
    }
    out
}

/// Whether the marks go inside those of `span` when both are around the same characters.
fn goes_inside(span: &Span, links: Links) -> bool {
    span.marks.kind == MarkKind::Link && links == Links::Inside
}

/// The runs of characters with the same mark.
pub(super) fn runs(wanted: &Wanted) -> Vec<(Range<usize>, &'static str)> {
    let mut at = 0;
    let mut out = Vec::new();
    for run in wanted.chunk_by(|a, b| a == b) {
        if let Some(mark) = run[0] {
            out.push((at..at + run.len(), mark));
        }
        at += run.len();
    }
    out
}

//! Writes the marks of one format around other characters than before. No other mark moves, so the marks of
//! this format are split where they would cross another.

use std::borrow::Cow;
use std::ops::Range;

use nagira_core::newline::is_break;

use crate::edit::marks::code_marks;
use crate::edit::paragraph::Paragraph;
use crate::edit::shown::{IMAGE, MarkKind, Marks, Shown, read};
use crate::indent::Walk;
use crate::pieces::{Piece, line_end, line_start, split};

/// The mark of the format around each character, or that it gets.
pub(super) type Wanted<'a> = Vec<Option<&'a str>>;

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
    /// Those of the format that are not inside others of the same kind, as indexes of `spans`.
    outer: Vec<usize>,
}

/// A change of the source: what goes, and what comes there.
type Change<'a> = (Range<usize>, Cow<'a, str>);

impl<'a> Layout<'a> {
    pub fn new(paragraph: Paragraph<'a>, kind: MarkKind) -> Self {
        let mut layout = Self {
            spans: Vec::new(),
            outer: Vec::new(),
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
        let mut end = 0;
        for (index, Span { marks, .. }) in layout.spans.iter().enumerate() {
            if marks.kind == kind && marks.close.end > end {
                layout.outer.push(index);
                end = marks.close.end;
            }
        }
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

    /// Whether the character can be left out of the marks at their edge. A space in inline code cannot, unless
    /// it is the code that changes: other marks go around all of it.
    fn is_gap(&self, at: usize) -> bool {
        let is_in_code = self.paragraph.reading.shown[at].code.is_some();
        self.is_blank(at) && (!is_in_code || self.kind == MarkKind::Code)
    }

    /// The mark before the text of `marks`, which are of the format.
    pub fn mark(&self, marks: &Marks) -> Option<&'a str> {
        if self.kind == MarkKind::Code {
            let source: &'a str = self.paragraph.source;
            return source.get(marks.open.clone()).map(str::trim_ascii);
        }
        self.paragraph.mark(marks)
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
    pub fn wanted_before(&self) -> Wanted<'a> {
        let mut wanted = vec![None; self.paragraph.reading.shown.len()];
        for span in self.outer.iter().map(|&at| &self.spans[at]) {
            wanted[span.held.clone()].fill(self.mark(&span.marks));
        }
        wanted
    }

    /// Whether `run`, which has `mark`, already has marks of its own.
    pub fn is_as_before(&self, run: &Range<usize>, mark: &str) -> bool {
        let text = self.without_gaps(run.clone());
        let outer = |at: &usize| &self.spans[*at];
        let first = self
            .outer
            .partition_point(|at| outer(at).text.end < text.end);
        let same_end = self.outer[first..].iter().map(outer);
        same_end
            .take_while(|span| span.text.end == text.end)
            .any(|span| self.is_run_of(span, &text, mark))
    }

    fn is_run_of(&self, span: &Span, text: &Range<usize>, mark: &str) -> bool {
        let is_code = self.kind == MarkKind::Code;
        span.text == *text && (is_code || self.mark(&span.marks) == Some(mark))
    }

    /// Writes the format around the characters that have a mark in `wanted`. `None` if it does not read that
    /// way, or if anything else reads differently.
    pub fn write(&self, wanted: &Wanted<'a>, links: Links) -> Option<Written> {
        let parts: Vec<_> = runs(wanted)
            .into_iter()
            .flat_map(|(run, mark)| {
                let parts = if self.is_as_before(&run, mark) {
                    vec![self.without_gaps(run)]
                } else {
                    self.parts(self.without_gaps(run), links)
                };
                parts.into_iter().map(move |part| (part, mark))
            })
            .collect();
        let mut changes: Vec<Change<'_>> = Vec::new();
        let mut kept = Vec::new();
        for &index in &self.outer {
            let span = &self.spans[index];
            let at = parts.partition_point(|(part, _)| part.end <= span.text.start);
            let found = parts.get(at);
            if found.is_some_and(|(part, mark)| self.is_run_of(span, part, mark)) {
                kept.push(at);
                continue;
            }
            // The marks inside these go with them.
            let whole = span.marks.whole();
            let inside = self.spans[index..].iter().map(|span| &span.marks);
            let inside = inside.take_while(|marks| marks.open.start < whole.end);
            for marks in inside.filter(|marks| marks.kind == self.kind) {
                changes.push((marks.open.clone(), "".into()));
                changes.push((marks.close.clone(), "".into()));
            }
        }
        let mut has = vec![false; wanted.len()];
        for (at, (part, mark)) in parts.into_iter().enumerate() {
            has[part.clone()].fill(true);
            if kept.binary_search(&at).is_ok() {
                continue;
            }
            let (mut before, mut after) = (mark.into(), mark.into());
            if self.kind == MarkKind::Code {
                let (code, written) = self.as_code(&part);
                let (open, close) = code_marks(&code, mark.len());
                (before, after) = (open.into(), close.into());
                changes.extend(written);
            }
            let (open, close) = self.edges(&part, links);
            changes.push((open..open, before));
            changes.push((close..close, after));
        }
        let source = self.apply(changes);
        let places = self.read_again(&source, &has)?;
        Some(Written { source, places })
    }

    /// The source of the characters `part` in inline code, and the changes that make it: an escape or entity is
    /// the character it stands for.
    fn as_code(&self, part: &Range<usize>) -> (String, Vec<Change<'_>>) {
        let mut code = String::new();
        let mut changes = Vec::new();
        for shown in &self.paragraph.reading.shown[part.clone()] {
            let source = &self.paragraph.source[shown.range.clone()];
            let is_break = source.contains(is_break);
            if shown.code.is_some() || is_break || source == shown.text {
                code.push_str(source);
            } else {
                code.push_str(&shown.text);
                changes.push((shown.range.clone(), shown.text.as_ref().into()));
            }
        }
        (code, changes)
    }

    /// Cuts `run` where it would cross other marks.
    fn parts(&self, run: Range<usize>, links: Links) -> Vec<Range<usize>> {
        // Marks are nested, so a cut at one pair never crosses another.
        let mut cuts = vec![run.start, run.end];
        for span in self
            .spans
            .iter()
            .filter(|span| span.marks.kind != self.kind)
        {
            let held = &span.text;
            let is_around = run.start <= held.start && held.end <= run.end;
            if !held.is_empty() && (!is_around || self.goes_inside(span, links)) {
                let inside = |at: &usize| run.start < *at && *at < run.end;
                cuts.extend([held.start, held.end].into_iter().filter(inside));
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        let parts = cuts.windows(2).map(|cut| self.without_gaps(cut[0]..cut[1]));
        parts.filter(|part| !part.is_empty()).collect()
    }

    /// Whether the marks go inside those of `span` when both are around the same characters. Inline code has no
    /// other marks in it.
    fn goes_inside(&self, span: &Span, links: Links) -> bool {
        let is_link = span.marks.kind == MarkKind::Link;
        self.kind == MarkKind::Code || (is_link && links == Links::Inside)
    }

    /// Where the marks around the characters `part` go: around the other marks that hold nothing else.
    fn edges(&self, part: &Range<usize>, links: Links) -> (usize, usize) {
        let shown = &self.paragraph.reading.shown;
        let mut open = shown[part.start].range.start;
        let mut close = shown[part.end - 1].range.end;
        if self.kind == MarkKind::Code {
            return (open, close);
        }
        for span in &self.spans {
            let held = &span.text;
            let is_around = !held.is_empty() && part.start <= held.start && held.end <= part.end;
            if span.marks.kind == self.kind || !is_around || self.goes_inside(span, links) {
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
        let is_code = self.kind == MarkKind::Code;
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
            let has_same_code = if is_code {
                self.is_gap(at) || is.code.is_some() == has[at]
            } else {
                is.code.is_some() == was.code.is_some()
            };
            // Two links side by side must not become one, nor one two.
            let joins = |shown: &[Shown<'_>]| {
                let last = at.checked_sub(1).map(|last| &shown[last]);
                last.map(|last| {
                    let same_code = is_code || last.code == shown[at].code;
                    (last.link == shown[at].link, same_code)
                })
            };
            is.text == was.text
                && formats
                && is.link.is_some() == was.link.is_some()
                && has_same_code
                && joins(&after.shown) == joins(&before.shown)
        };
        // HTML can become code, but text that was code must not become HTML.
        let (html, html_before) = (after.html.len(), before.html.len());
        let has_same_html = html == html_before || (is_code && html < html_before);
        let fits = after.shown.len() == before.shown.len()
            && has_same_html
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

/// The runs of characters with the same mark.
pub(super) fn runs<'a>(wanted: &Wanted<'a>) -> Vec<(Range<usize>, &'a str)> {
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

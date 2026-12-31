//! What a paragraph or heading shows: each character with its source, and the marks around it.

use std::borrow::Cow;
use std::ops::Range;

use crate::inline::{InlineKind, InlineRange, inlines};
use crate::pieces::{Definitions, Piece};

/// Stands for an image or a formula, which show no text of their own.
pub const IMAGE: &str = "\u{fffc}";

/// How many formats there are: bold, italic and struck.
pub(crate) const FORMATS: usize = 3;

/// A character as it shows, or what stands in the source for one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shown<'a> {
    /// Its source.
    pub range: Range<usize>,
    /// What it shows. A soft line break shows a space, and a hard one a `\n`. A space before a soft
    /// line break shows nothing.
    pub text: Cow<'a, str>,
    /// The bold, italic and struck text it is in, as indexes of [`Reading::marks`].
    pub formats: [Option<usize>; FORMATS],
    /// The inline code it is in.
    pub code: Option<usize>,
    /// The link it is in.
    pub link: Option<usize>,
}

impl Shown<'_> {
    /// Whether it is a space or line break outside inline code, where its format cannot be seen.
    pub(crate) fn is_gap(&self) -> bool {
        self.code.is_none() && matches!(self.text.as_ref(), "" | " " | "\n")
    }
}

/// What the marks around some text make of it. The first three are the formats, in their order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkKind {
    /// Bold text.
    Strong,
    /// Italic text.
    Emphasis,
    /// Struck text.
    Strikethrough,
    /// Inline code.
    Code,
    /// A link, whose closing mark has its address.
    Link,
}

/// A pair of marks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Marks {
    /// What they make.
    pub kind: MarkKind,
    /// The mark before the text.
    pub open: Range<usize>,
    /// The mark after it.
    pub close: Range<usize>,
}

impl Marks {
    /// Whether the marks are around `range`.
    pub(crate) fn hold(&self, range: &Range<usize>) -> bool {
        self.open.end <= range.start && range.end <= self.close.start
    }

    /// The text with its marks.
    pub(crate) fn whole(&self) -> Range<usize> {
        self.open.start..self.close.end
    }
}

/// A paragraph or heading as it shows.
#[derive(Clone, Debug)]
pub struct Reading<'a> {
    /// Its characters, in order.
    pub shown: Vec<Shown<'a>>,
    /// Its marks, outer ones before the ones inside them.
    pub marks: Vec<Marks>,
    /// Its raw HTML, which shows as written.
    pub html: Vec<Range<usize>>,
}

impl Reading<'_> {
    /// The characters whose source is in `range`.
    pub(crate) fn characters_in(&self, range: Range<usize>) -> Range<usize> {
        let first = self
            .shown
            .partition_point(|shown| shown.range.start < range.start);
        let last = self
            .shown
            .partition_point(|shown| shown.range.end <= range.end);
        first..last.max(first)
    }
}

/// Reads `piece`, a paragraph or heading of `text`.
#[must_use]
pub fn read<'a>(text: &'a str, piece: &Piece, definitions: &Definitions) -> Reading<'a> {
    let inlines = inlines(text, piece, definitions);
    let marks = marks(text, &inlines);
    let content = piece.content.start as usize..piece.content.end as usize;
    let mut shown: Vec<(Range<usize>, Cow<'a, str>)> = Vec::new();
    for inline in &inlines {
        let range = usize_range(inline.range);
        match &inline.kind {
            InlineKind::Text | InlineKind::Html => push_characters(&mut shown, text, range),
            InlineKind::Code { content } => {
                push_characters(&mut shown, text, usize_range(*content));
            }
            // One that does not fit in the bytes of its source shows as written.
            InlineKind::Character(character) if character.len() > range.len() => {
                push_characters(&mut shown, text, range);
            }
            InlineKind::Character(character) => shown.push((range, character.clone().into())),
            InlineKind::Image { .. } | InlineKind::Math { .. } => {
                shown.push((range, IMAGE.into()));
            }
            InlineKind::SoftBreak | InlineKind::HardBreak => {
                let end = shown.last().map_or(content.start, |(range, _)| range.end);
                if let Some(before) = text.get(end..range.start) {
                    let spaces = before.len() - before.trim_end_matches([' ', '\t']).len();
                    let start = range.start - spaces;
                    shown.extend((start..range.start).map(|at| (at..at + 1, "".into())));
                }
                let is_hard = inline.kind == InlineKind::HardBreak;
                push_break(&mut shown, range, if is_hard { "\n" } else { " " });
            }
            InlineKind::Emphasis
            | InlineKind::Strong
            | InlineKind::Strikethrough
            | InlineKind::Link { .. } => {}
        }
    }
    let words = text[content.clone()].trim_end_matches([' ', '\t']).len();
    let end = shown.last().map_or(content.start, |(range, _)| range.end);
    push_characters(
        &mut shown,
        text,
        end.max(content.start + words)..content.end,
    );
    let html = inlines
        .iter()
        .filter(|inline| inline.kind == InlineKind::Html);
    Reading {
        shown: with_marks(shown, &marks),
        html: html.map(|inline| usize_range(inline.range)).collect(),
        marks,
    }
}

/// Gives each character the marks around it.
fn with_marks<'a>(shown: Vec<(Range<usize>, Cow<'a, str>)>, marks: &[Marks]) -> Vec<Shown<'a>> {
    let mut around = Around::new(marks);
    shown
        .into_iter()
        .map(|(range, text)| {
            around.go_to(range.start);
            Shown {
                formats: [
                    around.innermost(MarkKind::Strong, &range),
                    around.innermost(MarkKind::Emphasis, &range),
                    around.innermost(MarkKind::Strikethrough, &range),
                ],
                code: around.innermost(MarkKind::Code, &range),
                link: around.innermost(MarkKind::Link, &range),
                range,
                text,
            }
        })
        .collect()
}

/// The marks around a place that moves forward.
struct Around<'a> {
    marks: &'a [Marks],
    /// The first of `marks` that starts after the place.
    next: usize,
    /// The marks around the place, outer ones first.
    open: Vec<usize>,
}

impl<'a> Around<'a> {
    fn new(marks: &'a [Marks]) -> Self {
        Self {
            marks,
            next: 0,
            open: Vec::new(),
        }
    }

    fn go_to(&mut self, at: usize) {
        while let Some(marks) = self.marks.get(self.next)
            && marks.open.start <= at
        {
            self.open.push(self.next);
            self.next += 1;
        }
        self.open.retain(|&index| self.marks[index].close.end > at);
    }

    fn innermost(&self, kind: MarkKind, range: &Range<usize>) -> Option<usize> {
        let mut open = self.open.iter().rev().copied();
        open.find(|&index| self.marks[index].kind == kind && self.marks[index].hold(range))
    }
}

fn push_characters<'a>(
    shown: &mut Vec<(Range<usize>, Cow<'a, str>)>,
    text: &'a str,
    range: Range<usize>,
) {
    for (at, character) in text[range.clone()].char_indices() {
        let start = range.start + at;
        let place = start..start + character.len_utf8();
        shown.push((place.clone(), text[place].into()));
    }
}

/// Adds a line break. One in code or HTML comes after the characters there, and takes their place.
fn push_break(
    shown: &mut Vec<(Range<usize>, Cow<'_, str>)>,
    range: Range<usize>,
    text: &'static str,
) {
    let first = shown.partition_point(|(place, _)| place.end <= range.start);
    let last = shown.partition_point(|(place, _)| place.start < range.end);
    shown.splice(first..last.max(first), [(range, text.into())]);
}

/// The marks of `inlines`, which are those of `text`, outer ones before the ones inside them.
pub(super) fn marks(text: &str, inlines: &[InlineRange]) -> Vec<Marks> {
    let mut out = Vec::new();
    for (index, inline) in inlines.iter().enumerate() {
        let whole = usize_range(inline.range);
        let within = inlines[index + 1..]
            .iter()
            .map(|inline| usize_range(inline.range))
            .take_while(|range| range.end <= whole.end);
        let run = |mark: char| {
            let rest = &text[whole.clone()];
            rest.len() - rest.trim_start_matches(mark).len()
        };
        let (kind, inside) = match &inline.kind {
            InlineKind::Strong => (MarkKind::Strong, whole.start + 2..whole.end - 2),
            InlineKind::Emphasis => (MarkKind::Emphasis, whole.start + 1..whole.end - 1),
            InlineKind::Strikethrough => {
                let length = run('~').min(2);
                let inside = whole.start + length..whole.end - length;
                (MarkKind::Strikethrough, inside)
            }
            InlineKind::Code { content } => {
                // A line break at the end takes the start of the next line with it.
                let content = usize_range(*content);
                let last = within.map(|range| range.end).max();
                let end = last.map_or(content.end, |last| last.max(content.end));
                (MarkKind::Code, content.start..end)
            }
            InlineKind::Link { .. } => {
                let label = within.fold(None, |label: Option<Range<usize>>, range| {
                    Some(label.map_or(range.clone(), |label| label.start..label.end.max(range.end)))
                });
                (
                    MarkKind::Link,
                    label.unwrap_or(whole.start + 1..whole.start + 1),
                )
            }
            _ => continue,
        };
        out.push(Marks {
            kind,
            open: whole.start..inside.start,
            close: inside.end..whole.end,
        });
    }
    out
}

fn usize_range(range: nagira_core::ByteRange) -> Range<usize> {
    range.start as usize..range.end as usize
}

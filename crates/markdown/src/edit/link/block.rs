//! Changes the links of one paragraph. Each step is made only if everything else reads as before.

use std::borrow::Cow;
use std::ops::Range;

use super::address::{address_in, is_same, without_escapes, written};
use crate::edit::alone::{Change, apply, is_same_block};
use crate::edit::paragraph::Paragraph;
use crate::edit::shown::{IMAGE, MarkKind, Marks, Reading, Shown, read};
use crate::inline::{InlineKind, inlines};
use crate::pieces::{Definitions, Piece, PieceKind, split};

/// A paragraph or heading, and the characters of it that are a link or become one.
#[derive(Clone)]
pub(super) struct Block<'a> {
    pub source: Cow<'a, str>,
    pub piece: Piece,
    pub definitions: &'a Definitions,
    /// The characters.
    pub text: Range<usize>,
}

/// How a link says where it goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Form {
    /// With its address, as in `[a](b)`.
    Inline,
    /// With the label of a definition, as in `[a][b]` or `[a]`.
    Reference,
    /// Its text is the address, as in `<https://a.b>`.
    Address,
}

/// What a step does to the characters of the block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Text {
    /// The same ones show, with the same formats.
    Stays,
    /// They become these.
    Becomes,
}

impl<'a> Block<'a> {
    /// `paragraph` with its characters `text`.
    pub fn new(paragraph: &Paragraph<'a>, text: Range<usize>) -> Self {
        Self {
            source: paragraph.source.into(),
            piece: paragraph.piece.clone(),
            definitions: paragraph.definitions,
            text,
        }
    }

    /// A paragraph of nothing but a link.
    pub fn of_link(label: &str, address: &str, definitions: &'a Definitions) -> Option<Self> {
        [address, &without_escapes(address)]
            .into_iter()
            .find_map(|written_address| {
                let source = format!("[{label}]({})", written(written_address, false));
                let [piece] = split(&source).pieces.try_into().ok()?;
                let is_words = piece.kind == PieceKind::Paragraph;
                let shown = is_words.then(|| read(&source, &piece, definitions).shown.len())?;
                let block = Self {
                    source: source.into(),
                    piece,
                    definitions,
                    text: 0..shown,
                };
                let (_, found) = block.link()?;
                is_same(&found, address).then_some(block)
            })
    }

    /// Puts `link`, the source of a link, at byte `place`, where the text is empty.
    pub fn put_in(&mut self, place: usize, link: &str) -> Option<()> {
        let source = apply(&self.source, vec![(place..place, link.into())]);
        self.step(source, Text::Becomes, true)
    }

    fn paragraph(&self) -> Paragraph<'_> {
        Paragraph::from_source(&self.source, self.piece.clone(), self.definitions)
    }

    /// The form of the link and its address. `None` if the text is not all of one link.
    pub fn link(&self) -> Option<(Form, String)> {
        let paragraph = self.paragraph();
        let marks = link_marks(&paragraph, self.text.start)?;
        let text = marks.open.end..marks.close.start;
        if paragraph.reading.characters_in(text) != self.text {
            return None;
        }
        let form = match &self.source[marks.open.clone()] {
            "<" => Form::Address,
            _ if self.source[marks.close.clone()].starts_with("](") => Form::Inline,
            _ => Form::Reference,
        };
        let address = address_of(&self.source, &self.piece, self.definitions, marks)?;
        Some((form, address))
    }

    /// The address of the first link in the text.
    pub fn first_address(&self) -> Option<String> {
        let paragraph = self.paragraph();
        let mut links = self
            .text
            .clone()
            .filter_map(|at| link_marks(&paragraph, at));
        address_of(&self.source, &self.piece, self.definitions, links.next()?)
    }

    /// Makes the text a link to `address`. Links in it go, since a link cannot hold another. The marks that only
    /// a part of the text is in end before the link and start again in it, or the other way round.
    pub fn wrap(&mut self, address: &str) -> Option<()> {
        self.with_address(address, |block, address| {
            let end = format!("]({})", written(address, false));
            let source = block.wrapped(&end)?;
            block.step(source, Text::Stays, true)
        })
    }

    /// The source with `[` before the text and `end` after it.
    fn wrapped(&self, end: &str) -> Option<String> {
        let paragraph = self.paragraph();
        let edges = Edges::of(&paragraph.reading, &self.text)?;
        let mut changes: Vec<Change<'_>> = Vec::new();
        for link in edges.links {
            changes.push((link.open.clone(), "".into()));
            changes.push((link.close.clone(), "".into()));
        }
        let mark = |at: usize, mark: &Range<usize>| (at..at, self.source[mark.clone()].into());
        let (before, after) = (edges.before.iter(), edges.after.iter());
        let ends = before.clone().rev();
        changes.extend(ends.map(|marks| mark(edges.left_end, &marks.close)));
        changes.push((edges.open..edges.open, "[".into()));
        changes.extend(before.map(|marks| mark(edges.open, &marks.open)));
        let ends = after.clone().rev();
        changes.extend(ends.map(|marks| mark(edges.close, &marks.close)));
        changes.push((edges.close..edges.close, end.into()));
        changes.extend(after.map(|marks| mark(edges.right_start, &marks.open)));
        Some(apply(&self.source, changes))
    }

    /// Takes the link off its text.
    pub fn unwrap(&mut self) -> Option<()> {
        self.replace_marks("", "", false)
    }

    /// Changes the address of an inline link. Its title stays.
    pub fn readdress(&mut self, address: &str) -> Option<()> {
        let paragraph = self.paragraph();
        let close = link_marks(&paragraph, self.text.start)?.close.clone();
        let old = address_in(&self.source[close.clone()])?;
        let old = close.start + old.start..close.start + old.end;
        let is_in_brackets = self.source[old.clone()].starts_with('<');
        self.with_address(address, |block, address| {
            let new = written(address, is_in_brackets);
            let source = apply(&block.source, vec![(old.clone(), new.into())]);
            block.step(source, Text::Stays, true)
        })
    }

    /// Changes both the text and the address of a link that is written as its address.
    pub fn replace_address(&mut self, address: &str) -> Option<()> {
        let paragraph = self.paragraph();
        let marks = link_marks(&paragraph, self.text.start)?;
        let old = marks.open.end..marks.close.start;
        let source = apply(&self.source, vec![(old, address.into())]);
        let mut block = self.clone();
        block.step(source, Text::Becomes, true)?;
        let is_whole = block.label() == address && is_same(&block.link()?.1, address);
        is_whole.then(|| *self = block)
    }

    /// Runs `step` with `address`. If that reads as another address, it runs with one in which nothing is read as
    /// an escape or entity.
    fn with_address(
        &mut self,
        address: &str,
        step: impl Fn(&mut Self, &str) -> Option<()>,
    ) -> Option<()> {
        for written in [address, &without_escapes(address)] {
            let mut block = self.clone();
            let is_made = step(&mut block, written).is_some();
            let found = block.link().filter(|_| is_made);
            if found.is_some_and(|(_, found)| is_same(&found, address)) {
                *self = block;
                return Some(());
            }
        }
        None
    }

    /// Writes the label of a reference link that has none apart from its text, so that the text can change.
    pub fn expand_label(&mut self) -> Option<()> {
        let paragraph = self.paragraph();
        let marks = link_marks(&paragraph, self.text.start)?;
        if !matches!(&self.source[marks.close.clone()], "]" | "][]") {
            return Some(());
        }
        let label = &self.source[marks.open.end..marks.close.start];
        let close = format!("][{label}]");
        self.replace_marks("[", &close, true)
    }

    /// Writes `<address>` as a link with a text of its own.
    pub fn expand_address(&mut self, address: &str) -> Option<()> {
        self.with_address(address, |block, address| {
            block.replace_marks("[", &format!("]({})", written(address, false)), true)
        })
    }

    /// Writes other marks around the text of the link.
    fn replace_marks(&mut self, open: &str, close: &str, is_link: bool) -> Option<()> {
        let paragraph = self.paragraph();
        let marks = link_marks(&paragraph, self.text.start)?;
        let changes = vec![
            (marks.open.clone(), open.into()),
            (marks.close.clone(), close.into()),
        ];
        let new = apply(&self.source, changes);
        self.step(new, Text::Stays, is_link)
    }

    /// Changes the text to `label`. What both have at the start and at the end keeps its bytes.
    pub fn relabel(&mut self, label: &str) -> Option<()> {
        let is_link = self.link().is_some();
        let paragraph = self.paragraph();
        let shown = &paragraph.reading.shown[self.text.clone()];
        let (before, after) = in_common(shown, label);
        let length =
            |shown: &[Shown<'_>]| -> usize { shown.iter().map(|c| in_label(c).len()).sum() };
        let (start, end) = (
            length(&shown[..before]),
            length(&shown[shown.len() - after..]),
        );
        let rest = label.get(start..label.len() - end)?;
        let gone = self.text.start + before..self.text.end - after;
        if gone.is_empty() && rest.is_empty() {
            return Some(());
        }
        // An image has no text that could be written.
        if rest.contains(IMAGE) {
            return None;
        }
        let place = match shown.get(before) {
            Some(next) if before == 0 || !gone.is_empty() => next.range.start,
            _ => shown[before.checked_sub(1)?].range.end,
        };
        // Marks that lose all of their text can go, but not the link and what else is around all of the text: the
        // new text is in those. Only if it would read as another text there, they go too.
        let mut within = self.paragraph();
        let ends = shown.first().zip(shown.last());
        within.reading.marks.retain(|marks| {
            !ends.is_some_and(|(first, last)| marks.hold(&first.range) && marks.hold(&last.range))
        });
        let ways = [
            (&within, rest.is_empty()),
            (&within, !rest.is_empty()),
            (&paragraph, true),
        ]
        .map(|(from, with_marks)| from.plain(&gone, place, with_marks, rest, 0).source);
        let mut read_as_markdown = None;
        for new in ways {
            let mut block = self.clone();
            if block.step(new, Text::Becomes, is_link).is_none() {
                continue;
            }
            if block.label() == label {
                *self = block;
                return Some(());
            }
            read_as_markdown = read_as_markdown.or(Some(block));
        }
        *self = read_as_markdown?;
        Some(())
    }

    /// Where the part of the text is in the source that goes when it becomes `label`.
    pub fn gone(&self, label: &str) -> Range<usize> {
        let paragraph = self.paragraph();
        let shown = &paragraph.reading.shown[self.text.clone()];
        let (before, after) = in_common(shown, label);
        let gone = &shown[before..shown.len() - after];
        let ends = gone.first().zip(gone.last());
        ends.map_or(0..0, |(first, last)| first.range.start..last.range.end)
    }

    /// The text as it shows, in one line.
    pub fn label(&self) -> String {
        let paragraph = self.paragraph();
        let shown = paragraph.reading.shown[self.text.clone()].iter();
        shown.map(in_label).collect()
    }

    /// Where the text starts and ends in the source.
    pub fn place(&self) -> Range<usize> {
        let paragraph = self.paragraph();
        let shown = &paragraph.reading.shown[self.text.clone()];
        let ends = shown.first().zip(shown.last());
        ends.map_or(0..0, |(first, last)| first.range.start..last.range.end)
    }

    /// Makes the lines of the block `source`, if everything but the text reads as before, and the text is one
    /// link then or in none.
    fn step(&mut self, source: String, text: Text, is_link: bool) -> Option<()> {
        let before = self.paragraph();
        let piece = before.piece_in(&source);
        let after = read(&source, &piece, self.definitions);
        let (old, new) = (&before.reading.shown, &after.shown);
        let rest = old.len() - self.text.end;
        let end = new.len().checked_sub(rest)?;
        let changed = self.text.start..end;
        if changed.is_empty() {
            return None;
        }
        let is_same = |(old, new): (&Shown<'_>, &Shown<'_>)| {
            let marks = |shown: &Shown<'_>| shown.formats.map(|marks| marks.is_some());
            old.text == new.text
                && old.code.is_some() == new.code.is_some()
                && (old.is_gap() || marks(old) == marks(new))
        };
        let is_same_outside = |(old, new): (&Shown<'_>, &Shown<'_>)| {
            is_same((old, new)) && old.link.is_some() == new.link.is_some()
        };
        let link = new[changed.start].link;
        let is_one = new[changed.clone()].iter().all(|shown| shown.link == link);
        let outside = || new[..changed.start].iter().chain(&new[end..]);
        let is_apart = !is_link || outside().all(|shown| shown.link != link);
        let outside_before = old[..changed.start].iter().chain(&old[self.text.end..]);
        let stays = text == Text::Becomes
            || (changed == self.text
                && old[changed.clone()]
                    .iter()
                    .zip(&new[changed.clone()])
                    .all(is_same)
                && before.reading.html.len() == after.html.len());
        let fits = link.is_some() == is_link
            && is_one
            && is_apart
            && stays
            && outside_before.zip(outside()).all(is_same_outside)
            && is_same_block(&before, &source);
        if !fits {
            return None;
        }
        self.source = source.into();
        self.piece = piece;
        self.text = changed;
        Some(())
    }
}

/// Where the marks of a new link go, and those of other kinds that end and start again there.
struct Edges<'a> {
    open: usize,
    close: usize,
    /// Where the text before the link ends, and where the text after it starts.
    left_end: usize,
    right_start: usize,
    /// The links in the text.
    links: Vec<&'a Marks>,
    /// The marks around the text before the link and a part of the link.
    before: Vec<&'a Marks>,
    /// The marks around a part of the link and the text after it.
    after: Vec<&'a Marks>,
}

impl<'a> Edges<'a> {
    fn of(reading: &'a Reading<'_>, text: &Range<usize>) -> Option<Self> {
        let shown = &reading.shown;
        let (first, last) = (text.start, text.end.checked_sub(1)?);
        let left = (0..first).rev().find(|&at| !shown[at].is_gap());
        let right = (text.end..shown.len()).find(|&at| !shown[at].is_gap());
        let source = shown[first].range.start..shown[last].range.end;
        let mut edges = Self {
            open: source.start,
            close: source.end,
            left_end: left.map_or(source.start, |at| shown[at].range.end),
            right_start: right.map_or(source.end, |at| shown[at].range.start),
            links: Vec::new(),
            before: Vec::new(),
            after: Vec::new(),
        };
        for marks in &reading.marks {
            if marks.kind == MarkKind::Link {
                if marks.open.start < source.end && source.start < marks.close.end {
                    edges.links.push(marks);
                }
                continue;
            }
            let holds = |at: usize| marks.hold(&shown[at].range);
            let (holds_left, holds_right) = (left.is_some_and(holds), right.is_some_and(holds));
            match (holds_left, holds(first), holds(last), holds_right) {
                // The link goes inside the marks around all of its text, but not into inline code.
                (_, true, true, _) if marks.kind != MarkKind::Code => {}
                (true, true, false, _) => edges.before.push(marks),
                (_, false, true, true) => edges.after.push(marks),
                (true, false, ..) => edges.left_end = edges.left_end.max(marks.close.end),
                (.., false, true) => edges.right_start = edges.right_start.min(marks.open.start),
                (_, holds_first, holds_last, _) => {
                    if holds_first {
                        edges.open = edges.open.min(marks.open.start);
                    }
                    if holds_last {
                        edges.close = edges.close.max(marks.close.end);
                    }
                }
            }
        }
        Some(edges)
    }
}

/// How many characters `shown` and `label` have in common at the start and at the end.
fn in_common(shown: &[Shown<'_>], label: &str) -> (usize, usize) {
    let mut rest = label;
    let mut before = 0;
    while let Some(next) = shown.get(before)
        && let Some(after) = rest.strip_prefix(in_label(next))
    {
        rest = after;
        before += 1;
    }
    let mut after = 0;
    for last in shown[before..].iter().rev() {
        let Some(before) = rest.strip_suffix(in_label(last)) else {
            break;
        };
        rest = before;
        after += 1;
    }
    (before, after)
}

/// What a character is in the text of the form, which has one line.
fn in_label<'a>(shown: &'a Shown<'_>) -> &'a str {
    match shown.text.as_ref() {
        "\n" => " ",
        text => text,
    }
}

/// The marks of the link that character `at` is in.
fn link_marks<'a>(paragraph: &'a Paragraph<'_>, at: usize) -> Option<&'a Marks> {
    let link = paragraph.reading.shown.get(at)?.link?;
    paragraph.reading.marks.get(link)
}

/// Where the link with `marks` goes.
fn address_of(
    source: &str,
    piece: &Piece,
    definitions: &Definitions,
    marks: &Marks,
) -> Option<String> {
    let mut links = inlines(source, piece, definitions).into_iter();
    links.find_map(|inline| match inline.kind {
        InlineKind::Link { dest } if inline.range.start as usize == marks.open.start => Some(dest),
        _ => None,
    })
}

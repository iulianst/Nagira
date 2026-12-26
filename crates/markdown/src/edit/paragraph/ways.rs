//! The ways to write a paragraph after an edit, and which of them shows what it has to.

use std::ops::Range;

use nagira_core::replacement::is_inside_crlf;

use super::{Paragraph, Wanted};
use crate::edit::marks::{Link, code_marks, with_less_format, write};
use crate::edit::shown::{IMAGE, Shown, read};
use crate::edit::{is_blank, push_apart};
use crate::pieces::{Piece, PieceKind, line_end, split, trim_break};

/// How well a way of writing an edit shows what is wanted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fit {
    /// Other characters.
    Wrong,
    /// The right characters, some of them with another format.
    Characters,
    /// Everything but the format of the new text.
    AllButNew,
    /// Everything.
    Exact,
}

/// The paragraph after an edit, written in some way, and where the caret is in it.
pub(in crate::edit) struct Written {
    pub source: String,
    pub caret: usize,
}

/// The characters an edit takes out, and what it puts in their place.
pub(super) struct Change<'a> {
    /// The characters shown that go.
    pub gone: Range<usize>,
    /// What has to show after the edit.
    pub wanted: Vec<Wanted<'a>>,
    /// The new characters in `wanted`.
    pub new: Range<usize>,
    /// Where the old characters after the edit start in `wanted`.
    pub rest: usize,
    /// Where the caret is, as an index of `wanted`.
    pub caret: usize,
}

/// How often the text that an edit made is read again, once for each formula in it that is a part of something else.
const MOST_READINGS: usize = 4;

impl Wanted<'_> {
    fn is_formula(&self) -> bool {
        self.text == IMAGE && self.source.starts_with('$')
    }
}

impl Paragraph<'_> {
    /// The first way to write `change` that fits. `text` is what it puts in, with the caret at
    /// `caret` in it. `first` is where the caret was, which is tried first.
    pub(super) fn best(
        &self,
        change: &Change<'_>,
        first: Option<usize>,
        text: &str,
        caret: usize,
    ) -> Written {
        let mut all_but_new = None;
        let mut other_block = None;
        let mut formula = None;
        let mut places = self.places(&change.gone);
        if let Some(first) = first.and_then(|first| places.iter().position(|&at| at == first)) {
            places[..=first].rotate_right(1);
        }
        for (index, &place) in places.iter().enumerate() {
            for with_marks in [true, false] {
                let written = self.plain(&change.gone, place, with_marks, text, caret);
                match self.fit(&written.source, &change.wanted) {
                    Fit::Exact => return written,
                    Fit::AllButNew => all_but_new = all_but_new.or(Some(written)),
                    _ if formula.is_none()
                        && with_marks
                        && self.makes_formula(&written.source, &change.wanted) =>
                    {
                        formula = Some(written);
                    }
                    _ if index == 0 && with_marks && self.is_other_block(&written.source) => {
                        other_block = Some(written);
                    }
                    _ => {}
                }
            }
        }
        // Text that makes a formula is written as it is, with the marks beside it.
        if let Some(written) = formula {
            return written;
        }
        // Text that makes another kind of block is Markdown being written.
        if let (None, Some(written)) = (&all_but_new, other_block) {
            return written;
        }
        let area = self.area(change);
        let again = |wanted: &[Wanted<'_>], least: Fit| {
            let written = self.write_area(change, &area, wanted)?;
            let fit = self.fit(&written, &change.wanted);
            (fit != Fit::Wrong && (fit == least || least == Fit::Characters)).then(|| Written {
                caret: self.caret_in(&written, change),
                source: written,
            })
        };
        let wanted = &change.wanted[area.wanted.clone()];
        if let Some(written) = again(wanted, Fit::Exact) {
            return written;
        }
        if let Some(written) = all_but_new {
            return written;
        }
        let at = change.new.start - area.wanted.start;
        with_less_format(wanted, at)
            .find_map(|wanted| again(&wanted, Fit::Characters))
            .unwrap_or_else(|| self.plain(&change.gone, places[0], true, text, caret))
    }

    /// As [`Paragraph::best`], with one pair of marks around the new text and formatted text beside it. Where
    /// those would cross other marks, they are joined on one side only, or not at all.
    pub(super) fn best_joined(
        &self,
        change: &mut Change<'_>,
        first: usize,
        text: &str,
        caret: usize,
    ) -> Written {
        if change.formatted_neighbours() == (None, None) {
            return self.best(change, Some(first), text, caret);
        }
        let apart = change.wanted.clone();
        let mut best = None;
        for sides in [[true, true], [true, false], [false, true], [false, false]] {
            change.wanted.clone_from(&apart);
            change.format_spaces(sides);
            let written = self.best(change, Some(first), text, caret);
            if self.fit(&written.source, &change.wanted) == Fit::Exact {
                return written;
            }
            best = best.or(Some(written));
        }
        best.unwrap_or_else(|| self.plain(&change.gone, first, true, text, caret))
    }

    /// Where text in place of `gone` can go: at each stop between the marks there.
    pub(super) fn places(&self, gone: &Range<usize>) -> Vec<usize> {
        let shown = &self.reading.shown;
        let content = self.piece.content;
        let first = gone
            .start
            .checked_sub(1)
            .map_or(content.start as usize, |at| shown[at].range.end);
        let last = shown
            .get(gone.end)
            .map_or(content.end as usize, |after| after.range.start);
        let mut places = vec![first, last];
        for marks in &self.reading.marks {
            places.extend([
                marks.open.start,
                marks.open.end,
                marks.close.start,
                marks.close.end,
            ]);
        }
        let inside = |at: usize| {
            shown[gone.clone()]
                .iter()
                .any(|character| character.range.start < at && at < character.range.end)
        };
        places.retain(|&at| first <= at && at <= last && !inside(at));
        places.sort_unstable();
        places.dedup();
        places
    }

    /// The paragraph without the characters `gone`, and with `text` at `place`. The marks that have
    /// nothing left between them go too, if `with_marks` is set.
    pub(in crate::edit) fn plain(
        &self,
        gone: &Range<usize>,
        place: usize,
        with_marks: bool,
        text: &str,
        caret: usize,
    ) -> Written {
        let shown = &self.reading.shown;
        let mut cuts: Vec<Range<usize>> = shown[gone.clone()]
            .iter()
            .map(|character| character.range.clone())
            .collect();
        if with_marks && !gone.is_empty() {
            for marks in &self.reading.marks {
                let mut inside = (0..shown.len()).filter(|&at| marks.hold(&shown[at].range));
                if inside.all(|at| gone.contains(&at)) {
                    cuts.extend([marks.open.clone(), marks.close.clone()]);
                }
            }
            cuts.sort_unstable_by_key(|cut| cut.start);
        }
        let mut source = String::with_capacity(self.source.len() + text.len());
        let mut at = 0;
        let mut put = None;
        let end = self.source.len();
        for cut in cuts.into_iter().chain(std::iter::once(end..end)) {
            if put.is_none() && place <= cut.start {
                push_apart(&mut source, &self.source[at..place.max(at)]);
                put = Some(source.len());
                source.push_str(text);
                at = at.max(place);
            }
            push_apart(&mut source, &self.source[at.min(cut.start)..cut.start]);
            at = at.max(cut.end);
        }
        let caret = put.unwrap_or(source.len()) + caret;
        let is_inside = is_inside_crlf(&source, caret);
        Written {
            caret: caret + usize::from(is_inside),
            source,
        }
    }

    /// The paragraph without any text. The underline of a heading goes too: alone it would be text.
    pub(super) fn emptied(&self) -> Written {
        let content = self.piece.content.start as usize..self.piece.content.end as usize;
        let below = line_end(self.source, content.end);
        let underline = below..line_end(self.source, below);
        let has_underline = matches!(self.piece.kind, PieceKind::Heading(_))
            && !is_blank(&self.source[underline.clone()]);
        let end = if has_underline {
            trim_break(self.source, underline.end)
        } else {
            content.end
        };
        Written {
            source: [&self.source[..content.start], &self.source[end..]].concat(),
            caret: content.start,
        }
    }

    /// The piece after an edit that makes its lines `source`.
    pub(in crate::edit) fn piece_in(&self, source: &str) -> Piece {
        let mut piece = self.piece.clone();
        let after = self.source.len() - piece.content.end as usize;
        piece.content.end = source.len().saturating_sub(after) as u32;
        piece.range.end = source.len() as u32;
        piece
    }

    /// How well `source` shows what is wanted.
    fn fit(&self, source: &str, wanted: &[Wanted<'_>]) -> Fit {
        let shown = self.shown_in(source, wanted);
        let same = shown.len() == wanted.len()
            && shown.iter().zip(wanted).all(|(is, want)| {
                is.text == want.text
                    || (is.text.is_empty() && source[is.range.clone()] == *want.source)
            });
        if !same {
            return Fit::Wrong;
        }
        let mut fit = Fit::Exact;
        for (at, (is, want)) in shown.iter().zip(wanted).enumerate() {
            let joins = at > 0
                && ((shown[at - 1].code == is.code) != (wanted[at - 1].code == want.code)
                    || (shown[at - 1].link == is.link) != (wanted[at - 1].link == want.link));
            let same = is.code.is_some() == want.code.is_some()
                && is.link.is_some() == want.link.is_some()
                && !joins
                && (want.is_gap()
                    || is.formats.map(|marks| marks.is_some())
                        == want.formats.map(|mark| mark.is_some()));
            if !same {
                if !want.is_new {
                    return Fit::Characters;
                }
                fit = Fit::AllButNew;
            }
        }
        fit
    }

    /// What `source` shows. A formula in `wanted` is one character also where it is text now or in another formula:
    /// what is beside it needs other signs then, and those come later. So text beside a formula is written as beside
    /// an image.
    fn shown_in<'s>(&self, source: &'s str, wanted: &[Wanted<'_>]) -> Vec<Shown<'s>> {
        let piece = self.piece_in(source);
        let shown = read(source, &piece, self.definitions).shown;
        let mut again: Option<(String, Vec<Shown<'static>>)> = None;
        let mut formulas = Vec::new();
        let mut readings = 0;
        for own in formulas_in(source, wanted) {
            let state = match &again {
                None => reads_as(&shown, &own),
                Some((_, shown)) => reads_as(shown, &own),
            };
            match state {
                ReadsAs::Formula => continue,
                ReadsAs::Text => {}
                ReadsAs::Other if readings == MOST_READINGS => break,
                ReadsAs::Other => {
                    // It is read again with commas in its place: they are only text, and marks see them as they see a `$`.
                    readings += 1;
                    let mut plain = again.map_or_else(|| source.to_owned(), |(plain, _)| plain);
                    plain.replace_range(own.clone(), &",".repeat(own.len()));
                    let shown = read(&plain, &piece, self.definitions).shown;
                    let shown = shown.into_iter().map(owned).collect();
                    again = Some((plain, shown));
                }
            }
            formulas.push(own);
        }
        let shown = again.map_or(shown, |(_, shown)| shown);
        if formulas.is_empty() {
            shown
        } else {
            with_formulas(shown, &formulas)
        }
    }

    /// Whether `source` shows what is wanted, but for text that is a formula there, with its signs.
    fn makes_formula(&self, source: &str, wanted: &[Wanted<'_>]) -> bool {
        let shown = read(source, &self.piece_in(source), self.definitions).shown;
        if shown.len() >= wanted.len() {
            return false;
        }
        let mut wanted = wanted.iter().peekable();
        for is in &shown {
            let own = &source[is.range.clone()];
            // An image takes the text of a link: a `!` typed before that is text.
            let is_formula = is.text == IMAGE && own.starts_with('$');
            if is_formula && wanted.peek().is_some_and(|want| want.text != IMAGE) {
                let mut rest = own;
                while let Some(first) = rest.chars().next() {
                    // Marks and addresses in the formula are no text of their own.
                    let want = wanted.next_if(|want| rest.starts_with(&*want.source));
                    // Text typed behind a link does not go into it.
                    if want
                        .is_some_and(|want| want.is_new && want.link.is_none() && is.link.is_some())
                    {
                        return false;
                    }
                    rest = &rest[want.map_or(first.len_utf8(), |want| want.source.len())..];
                }
                continue;
            }
            let is_same = wanted.next().is_some_and(|want| {
                let formats = want.formats.map(|mark| mark.is_some());
                let has_formats =
                    want.is_gap() || is.formats.map(|marks| marks.is_some()) == formats;
                is.text == want.text
                    && is.code.is_some() == want.code.is_some()
                    && is.link.is_some() == want.link.is_some()
                    && has_formats
            });
            if !is_same {
                return false;
            }
        }
        wanted.next().is_none()
    }

    /// Whether `source` is no longer a paragraph, when read without what is around it.
    fn is_other_block(&self, source: &str) -> bool {
        let is_paragraph = |source: &str, piece: &Piece| {
            let words = crate::inline::unprefixed(source, piece);
            let pieces = split(&words).pieces;
            pieces.len() == 1 && pieces[0].kind == PieceKind::Paragraph
        };
        self.piece.kind != PieceKind::Cell
            && is_paragraph(self.source, &self.piece)
            && !is_paragraph(source, &self.piece_in(source))
    }

    /// What has to be written again to put the marks at `change` right.
    fn area(&self, change: &Change<'_>) -> Area {
        let shown = &self.reading.shown;
        let places = self.places(&change.gone);
        let (mut start, mut end) = (places[0], places[places.len() - 1]);
        let (left, right) = change.formatted_neighbours();
        // Spaces that come with the new text can be neighbours too, and are in no source yet.
        if let Some(left) = left.filter(|left| *left < change.gone.start) {
            start = start.min(shown[left].range.end);
        }
        if let Some(right) = right.and_then(|right| right.checked_sub(change.rest)) {
            end = end.max(shown[change.gone.end + right].range.start);
        }
        loop {
            let touching = self.reading.marks.iter().filter(|marks| {
                let whole = marks.whole();
                whole.start <= end && whole.end >= start
            });
            let (first, last) = touching.fold((start, end), |(first, last), marks| {
                (first.min(marks.open.start), last.max(marks.close.end))
            });
            if (first, last) == (start, end) {
                break;
            }
            (start, end) = (first, last);
        }
        let before = shown.partition_point(|character| character.range.end <= start);
        let after = shown.partition_point(|character| character.range.start < end);
        let before = before.min(change.gone.start);
        let after = shown.len() - after.max(change.gone.end);
        Area {
            source: start..end,
            wanted: before..change.wanted.len() - after,
        }
    }

    /// The paragraph with `wanted` written in the place of `area`.
    fn write_area(
        &self,
        change: &Change<'_>,
        area: &Area,
        wanted: &[Wanted<'_>],
    ) -> Option<String> {
        let shown = &self.reading.shown;
        let edited = |link: usize| {
            let gone = shown[change.gone.clone()].iter();
            gone.map(|character| character.link)
                .chain(change.wanted[change.new.clone()].iter().map(|new| new.link))
                .any(|found| found == Some(link))
        };
        let link = |index: usize| {
            let marks = &self.reading.marks[index];
            Link {
                source: &self.source[marks.whole()],
                open: &self.source[marks.open.clone()],
                close: &self.source[marks.close.clone()],
                around: self.marks_around(index),
                is_edited: edited(index),
            }
        };
        let new_code: String = wanted
            .iter()
            .filter(|c| c.is_new)
            .map(|c| &*c.text)
            .collect();
        let (open, close) = code_marks(&new_code, 1);
        let code = |index: usize| {
            let Some(marks) = self.reading.marks.get(index) else {
                return (open.as_str(), close.as_str());
            };
            (
                &self.source[marks.open.clone()],
                &self.source[marks.close.clone()],
            )
        };
        let again = write(wanted, &link, &code);
        let (start, end) = (area.source.start, area.source.end);
        Some([self.source.get(..start)?, &again, self.source.get(end..)?].concat())
    }

    /// Where the caret is in `source`, which is `change` as [`Paragraph::fit`] reads it.
    fn caret_in(&self, source: &str, change: &Change<'_>) -> usize {
        let shown = self.shown_in(source, &change.wanted);
        let before = change.caret.checked_sub(1).and_then(|at| shown.get(at));
        before.map_or(self.piece.content.start as usize, |before| before.range.end)
    }
}

fn owned(shown: Shown<'_>) -> Shown<'static> {
    Shown {
        range: shown.range,
        text: shown.text.into_owned().into(),
        formats: shown.formats,
        code: shown.code,
        link: shown.link,
    }
}

/// What a formula is in a text where it was one before.
enum ReadsAs {
    Formula,
    /// Each of its characters shows, all in the same format.
    Text,
    /// It is a part of something else, or its characters are marks there.
    Other,
}

fn reads_as(shown: &[Shown<'_>], own: &Range<usize>) -> ReadsAs {
    let first = shown.partition_point(|shown| shown.range.start < own.start);
    let last = shown.partition_point(|shown| shown.range.start < own.end);
    let inside = &shown[first..last];
    if matches!(inside, [one] if one.text == IMAGE && one.range == *own) {
        return ReadsAs::Formula;
    }
    let mut end = own.start;
    let is_text = inside.iter().all(|shown| {
        let is_next = shown.range.start == end && shown.text != IMAGE && !shown.text.is_empty();
        let first = &inside[0];
        end = shown.range.end;
        is_next
            && (shown.formats, shown.code, shown.link) == (first.formats, first.code, first.link)
    });
    if is_text && end == own.end {
        ReadsAs::Text
    } else {
        ReadsAs::Other
    }
}

/// Where the formulas in `wanted` are in `source`, which has the characters of `wanted` in this order, and marks.
fn formulas_in(source: &str, wanted: &[Wanted<'_>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    if !wanted.iter().any(Wanted::is_formula) {
        return out;
    }
    let mut from = 0;
    for want in wanted {
        let Some(at) = source[from..].find(&*want.source) else {
            continue;
        };
        let start = from + at;
        from = start + want.source.len();
        if want.is_formula() {
            out.push(start..from);
        }
    }
    out
}

/// `shown` with one character for each of `formulas`, which are in order.
fn with_formulas<'s>(shown: Vec<Shown<'s>>, formulas: &[Range<usize>]) -> Vec<Shown<'s>> {
    let mut out = Vec::with_capacity(shown.len());
    let mut formulas = formulas.iter().peekable();
    for mut is in shown {
        while formulas.next_if(|own| own.end <= is.range.start).is_some() {}
        let own = formulas.peek().filter(|own| own.start <= is.range.start);
        if let Some(own) = own {
            if own.start < is.range.start {
                continue;
            }
            (is.range, is.text) = ((*own).clone(), IMAGE.into());
        }
        out.push(is);
    }
    out
}

/// The part of a paragraph whose marks are written again.
struct Area {
    source: Range<usize>,
    /// The characters in it, as indexes of [`Change::wanted`].
    wanted: Range<usize>,
}

impl Change<'_> {
    /// The nearest character on each side with a format of the new text, when only spaces are between,
    /// as indexes of `wanted`.
    fn formatted_neighbours(&self) -> (Option<usize>, Option<usize>) {
        let Some(new) = self.wanted[self.new.clone()].first() else {
            return (None, None);
        };
        let shares = |character: &Wanted<'_>| {
            let pairs = character.formats.iter().zip(&new.formats);
            pairs.into_iter().any(|(a, b)| a.is_some() && a == b)
        };
        let nearest = |mut characters: Box<dyn Iterator<Item = usize>>| {
            characters
                .find(|&at| !self.wanted[at].is_space())
                .filter(|&at| !self.wanted[at].is_gap() && shares(&self.wanted[at]))
        };
        let left = nearest(Box::new((0..self.new.start).rev()));
        let right = nearest(Box::new(self.new.end..self.wanted.len()));
        (left, right)
    }

    /// Gives the spaces between the new text and formatted text beside it the format that both have, so
    /// that one pair of marks goes around all of it. `sides` says on which
    /// side of the new text it does so: before it and after it.
    fn format_spaces(&mut self, sides: [bool; 2]) {
        let Some(formats) = self.wanted[self.new.clone()].first().map(|new| new.formats) else {
            return;
        };
        let (left, right) = self.formatted_neighbours();
        let spaces = left.map_or(self.new.start, |left| left + 1)..self.new.start;
        let after = self.new.end..right.unwrap_or(self.new.end);
        let neighbours = [(left, spaces), (right, after)].into_iter().zip(sides);
        for ((neighbour, spaces), joins) in neighbours {
            let Some(neighbour) = neighbour.filter(|_| joins) else {
                continue;
            };
            let both = self.wanted[neighbour].formats;
            for space in &mut self.wanted[spaces] {
                for ((mark, new), other) in space.formats.iter_mut().zip(formats).zip(both) {
                    *mark = new.filter(|_| new == other);
                }
            }
        }
    }
}

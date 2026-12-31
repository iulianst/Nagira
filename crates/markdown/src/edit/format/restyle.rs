//! Gives characters of one paragraph a format or takes it off, in the first way that Markdown has a form for.

use std::ops::Range;

use super::layout::{Layout, Links, Span, Wanted, Written, runs};
use super::near::Near;
use super::{Format, is_word_part};
use crate::edit::paragraph::Paragraph;
use crate::edit::shown::{IMAGE, MarkKind, Marks, Shown};

/// How many bytes are read to find a form for one paragraph. Each try reads all of it, and a long one with many
/// words that have no form would take too long otherwise. What is not tried stays as it was.
const READ_BYTES: usize = 1024 * 1024;

/// Whether a command gives the format or takes it off.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Turn {
    On,
    Off,
}

/// A paragraph and the characters of it that a command is for.
pub(super) struct Restyle<'a> {
    layout: Layout<'a>,
    format: Format,
    /// The characters that are selected.
    selected: Range<usize>,
    /// Which of them can change: inline code or HTML cannot be formatted in part.
    can_change: Vec<bool>,
}

/// How new marks are chosen.
#[derive(Clone, Copy)]
struct Style<'a> {
    mark: &'a str,
    /// Whether text beside formatted text takes its marks instead, and shares them.
    joins: bool,
}

/// How much of the text that can change is looked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Extent {
    All,
    /// Any of it, which is found much sooner in a long paragraph.
    First,
}

/// How far the search for a form still goes.
struct Search {
    /// How many more forms can be read.
    tries: usize,
    extent: Extent,
}

/// The paragraph as far as it is changed.
struct Form<'a> {
    wanted: Wanted<'a>,
    written: Written,
}

impl<'a> Restyle<'a> {
    pub fn new(paragraph: Paragraph<'a>, selected: Range<usize>, format: Format) -> Self {
        let layout = Layout::new(paragraph, format.kind());
        let mut restyle = Self {
            can_change: vec![false; layout.paragraph.reading.shown.len()],
            layout,
            format,
            selected,
        };
        restyle.can_change[restyle.selected.clone()].fill(true);
        for whole in restyle.wholes() {
            restyle.keep_whole(&whole);
        }
        if format == Format::Code {
            restyle.keep_from_code();
        }
        restyle
    }

    /// Leaves out what inline code cannot hold: images, line breaks that show or have spaces before them, and
    /// the text of links that says where they go.
    fn keep_from_code(&mut self) {
        for (shown, can_change) in self
            .layout
            .paragraph
            .reading
            .shown
            .iter()
            .zip(&mut self.can_change)
        {
            *can_change &= !matches!(shown.text.as_ref(), "" | "\n" | IMAGE);
        }
        let spans = self.layout.spans.iter();
        let labels: Vec<_> = spans
            .filter(|span| self.is_label(&span.marks))
            .map(|span| span.held.clone())
            .collect();
        for label in labels {
            self.can_change[label].fill(false);
        }
    }

    /// Whether the marks are of a link without an address of its own: its text says where it goes.
    fn is_label(&self, marks: &Marks) -> bool {
        let close = &self.layout.paragraph.source[marks.close.clone()];
        marks.kind == MarkKind::Link && matches!(close, "]" | "][]" | ">")
    }

    /// The characters that can only change together.
    fn wholes(&self) -> Vec<Range<usize>> {
        let reading = &self.layout.paragraph.reading;
        let is_whole = |marks: &Marks| {
            let is_code = marks.kind == MarkKind::Code && self.format != Format::Code;
            is_code || self.is_label(marks)
        };
        let spans = self.layout.spans.iter();
        let html = reading.html.iter();
        spans
            .filter(|span| is_whole(&span.marks))
            .map(|span| span.held.clone())
            .chain(html.map(|html| reading.characters_in(html.clone())))
            .collect()
    }

    /// Leaves out the characters `whole` if only a part of their text is selected.
    fn keep_whole(&mut self, whole: &Range<usize>) {
        let is_selected = |at: usize| self.selected.contains(&at) || self.layout.is_blank(at);
        let is_whole = whole.clone().all(is_selected);
        let touches = whole.start < self.selected.end && self.selected.start < whole.end;
        if touches {
            self.can_change[whole.clone()].fill(is_whole);
        }
    }

    /// Whether the selected characters have the format, spaces aside.
    pub fn coverage(&self) -> Coverage {
        let shown = &self.layout.paragraph.reading.shown;
        let text = self
            .selected
            .clone()
            .filter(|&at| !self.layout.is_blank(at));
        let mut coverage = Coverage::default();
        for at in text {
            if self.format.is_on(&shown[at]) {
                coverage.has_some = true;
            } else {
                coverage.lacks_some = true;
            }
        }
        coverage
    }

    /// The last marks of the format in the paragraph.
    pub fn last_mark(&self) -> Option<&'static str> {
        let own = |span: &&Span| span.marks.kind == self.format.kind();
        let last = self.layout.spans.iter().rfind(own)?;
        self.layout.paragraph.mark(&last.marks)
    }

    /// The marks of the format nearest to the selection in the paragraph: those before it, or else after it.
    fn own_mark(&self) -> Option<&'static str> {
        let own = self.layout.spans.iter();
        let mut own = own.filter(|span| span.marks.kind == self.layout.kind);
        let before = own
            .clone()
            .rfind(|span| span.held.start <= self.selected.start);
        let nearest = before.or_else(|| own.next())?;
        self.layout.paragraph.mark(&nearest.marks)
    }

    /// Makes the change. `None` if there is none that Markdown has a form for.
    pub fn turn(&self, turn: Turn, piece: usize, near: &mut Near<'_>) -> Option<Written> {
        self.find(turn, piece, near, Extent::All)
    }

    /// Whether some of the text can change.
    pub fn can_turn(&self, turn: Turn, piece: usize, near: &mut Near<'_>) -> bool {
        self.find(turn, piece, near, Extent::First).is_some()
    }

    fn find(
        &self,
        turn: Turn,
        piece: usize,
        near: &mut Near<'_>,
        extent: Extent,
    ) -> Option<Written> {
        let words = if (self.format, turn) == (Format::Code, Turn::Off) {
            self.codes()
        } else {
            self.words()
        };
        if words.is_empty() {
            return None;
        }
        let styles = match turn {
            Turn::Off => Vec::new(),
            Turn::On => {
                let default = self.format.default_mark();
                let mark = match self.format {
                    // As many ticks as the text needs.
                    Format::Code => default,
                    _ => self.own_mark().unwrap_or_else(|| near.mark(piece)),
                };
                let style = |mark, joins| Style { mark, joins };
                vec![style(mark, true), style(mark, false), style(default, false)]
            }
        };
        let source = self.layout.paragraph.source;
        let mut form = Form {
            wanted: self.layout.wanted_before(),
            written: Written {
                source: source.to_owned(),
                places: Vec::new(),
            },
        };
        let mut search = Search {
            tries: READ_BYTES / source.len().max(1),
            extent,
        };
        self.change(&mut form, &words, &styles, &mut search);
        (form.written.source != source).then_some(form.written)
    }

    /// The inline code that can change. It is one text, so it stays code when only some of it could stop being
    /// code.
    fn codes(&self) -> Vec<Range<usize>> {
        let codes = self.layout.spans.iter();
        codes
            .filter(|span| span.marks.kind == MarkKind::Code)
            .map(|span| {
                let start = span.held.start.max(self.selected.start);
                start..span.held.end.min(self.selected.end).max(start)
            })
            .filter(|code| code.clone().any(|at| self.can_change[at]))
            .collect()
    }

    /// The words that can change.
    fn words(&self) -> Vec<Range<usize>> {
        let mut words: Vec<Range<usize>> = Vec::new();
        let is_text = |at: &usize| self.can_change[*at] && !self.layout.is_blank(*at);
        for at in self.selected.clone().filter(is_text) {
            match words.last_mut() {
                Some(word) if word.end == at => word.end += 1,
                _ => words.push(at..at + 1),
            }
        }
        words
    }

    /// Changes `words`, all together if that has a form, and otherwise as many of them as have one.
    fn change(
        &self,
        form: &mut Form<'a>,
        words: &[Range<usize>],
        styles: &[Style<'a>],
        search: &mut Search,
    ) {
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            return;
        };
        if search.tries == 0 {
            return;
        }
        if let Some(better) = self.first_form(form, first.start..last.end, styles, search) {
            *form = better;
            if search.extent == Extent::First {
                search.tries = 0;
            }
        } else if words.len() > 1 {
            let (left, right) = words.split_at(words.len() / 2);
            self.change(form, left, styles, search);
            self.change(form, right, styles, search);
        }
    }

    /// The first way to change all of `part` that Markdown has a form for. The marks can be inside a link
    /// that is formatted whole, and punctuation at the edges can stay out of them.
    fn first_form(
        &self,
        form: &Form<'a>,
        part: Range<usize>,
        styles: &[Style<'a>],
        search: &mut Search,
    ) -> Option<Form<'a>> {
        let mut ways = Vec::new();
        for style in styles {
            ways.push(self.with_format(&form.wanted, part.clone(), *style));
        }
        if styles.is_empty() {
            ways.push(self.without_format(&form.wanted, part));
        }
        let links: &[Links] = if self.format == Format::Code {
            &[Links::Inside]
        } else {
            let keeps = !styles.is_empty();
            // A formula at the edge stays in the marks if they work so. Beside a letter they do not.
            let trimmed: Vec<Wanted<'a>> = [true, false]
                .into_iter()
                .flat_map(|with_formulas| {
                    let ways = ways.iter();
                    ways.map(move |way| {
                        self.without_punctuation(way, &form.wanted, keeps, with_formulas)
                    })
                })
                .collect();
            ways.extend(trimmed);
            &[Links::Around, Links::Inside]
        };
        let mut done: Vec<Wanted<'a>> = Vec::new();
        for wanted in ways {
            if wanted == form.wanted || done.contains(&wanted) {
                continue;
            }
            for &links in links {
                search.tries = search.tries.checked_sub(1)?;
                let written = self.layout.write(&wanted, links);
                let is_other = |written: &Written| written.source != form.written.source;
                if let Some(written) = written.filter(is_other) {
                    return Some(Form { wanted, written });
                }
            }
            done.push(wanted);
        }
        None
    }

    /// `wanted` with the format on `part`. If it joins text with the same marks, the spaces between them take
    /// the format too, so that one pair of marks goes around all of it.
    fn with_format(&self, wanted: &Wanted<'a>, part: Range<usize>, style: Style<'a>) -> Wanted<'a> {
        let mut out = wanted.clone();
        let is_new = |at: usize| self.can_change[at] && wanted[at].is_none();
        let mut start = part.start;
        while let Some(first) = (start..part.end).find(|&at| is_new(at)) {
            let end = (first..part.end)
                .find(|&at| !is_new(at))
                .unwrap_or(part.end);
            start = end;
            if !style.joins {
                out[first..end].fill(Some(style.mark));
                continue;
            }
            let left = (0..first).rev().find(|&at| !self.is_free_space(&out, at));
            let right = (end..out.len()).find(|&at| !self.is_free_space(&out, at));
            let left_mark = left.and_then(|at| out[at]);
            let right_mark = right.and_then(|at| out[at]);
            let mark = left_mark.or(right_mark).unwrap_or(style.mark);
            if self.format == Format::Code {
                // Code right beside other code is one with it, whatever ticks that has.
                let rest = out[end..].iter_mut();
                rest.take_while(|mark| mark.is_some())
                    .for_each(|old| *old = Some(mark));
            }
            let from = left.filter(|_| left_mark == Some(mark));
            let to = right.filter(|_| right_mark == Some(mark));
            let run = from.map_or(first, |left| left + 1)..to.unwrap_or(end);
            out[run].fill(Some(mark));
        }
        out
    }

    /// Whether the character is a space that can take the format. As code it would look different.
    fn is_free_space(&self, wanted: &Wanted<'a>, at: usize) -> bool {
        let shown = &self.shown()[at];
        let is_space = shown.text == " " && shown.code.is_none() && wanted[at].is_none();
        is_space && self.format != Format::Code
    }

    /// `wanted` without the format on `part`. Marks of `_` do not work inside a word, so there the whole
    /// word loses them.
    fn without_format(&self, wanted: &Wanted<'a>, part: Range<usize>) -> Wanted<'a> {
        let mut out = wanted.clone();
        let is_whole_word = |at: usize| {
            wanted[at].is_some_and(|mark| mark.starts_with('_'))
                && self.shown()[at].code.is_none()
                && is_word_part(&self.shown()[at])
        };
        for at in part.filter(|&at| self.can_change[at]) {
            // The word of the character before can have taken it already.
            if out[at].take().is_none() {
                continue;
            }
            if !is_whole_word(at) {
                continue;
            }
            let before = (0..at).rev();
            let after = at + 1..out.len();
            for at in before.take_while(|&at| is_whole_word(at)) {
                out[at] = None;
            }
            for at in after.take_while(|&at| is_whole_word(at)) {
                out[at] = None;
            }
        }
        out
    }

    /// `wanted` with the punctuation and inline code at the edges of changed marks left out of them. Next to
    /// a letter, marks do not work with them inside. `keeps` is whether text that has the format in `before`
    /// keeps it, and `with_formulas` whether a formula at an edge stays in them.
    fn without_punctuation(
        &self,
        wanted: &Wanted<'a>,
        before: &Wanted<'a>,
        keeps: bool,
        with_formulas: bool,
    ) -> Wanted<'a> {
        let mut out = wanted.clone();
        let stays = |at: usize| {
            let shown = &self.shown()[at];
            (keeps && before[at].is_some())
                || (shown.code.is_none() && is_word_part(shown))
                || (with_formulas && self.layout.is_formula(at))
        };
        for (run, mark) in runs(wanted) {
            if self.layout.is_as_before(&run, mark) {
                continue;
            }
            let first = run.clone().find(|&at| stays(at)).unwrap_or(run.end);
            let last = run
                .clone()
                .rfind(|&at| stays(at))
                .map_or(first, |at| at + 1);
            out[run.start..first].fill(None);
            out[last..run.end].fill(None);
        }
        out
    }

    fn shown(&self) -> &[Shown<'a>] {
        &self.layout.paragraph.reading.shown
    }

    /// Where `at`, a place in the old source, is in `written`: at the end of the character before it, or at
    /// the start of the one after it if `is_start` is set.
    pub fn place(&self, written: &Written, at: usize, is_start: bool) -> usize {
        let Paragraph { source, piece, .. } = &self.layout.paragraph;
        if at < piece.content.start as usize {
            return at;
        }
        if at > piece.content.end as usize {
            return written.source.len() - (source.len() - at);
        }
        let shown = self.shown();
        let places = &written.places;
        if is_start {
            let next = shown.partition_point(|character| character.range.end <= at);
            if let Some(next) = places.get(next) {
                return next.start;
            }
        }
        let count = shown.partition_point(|character| character.range.start < at);
        let last = count.checked_sub(1).and_then(|last| places.get(last));
        last.map_or(piece.content.start as usize, |last| last.end)
    }
}

/// Which of the selected text has the format.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Coverage {
    pub has_some: bool,
    pub lacks_some: bool,
}

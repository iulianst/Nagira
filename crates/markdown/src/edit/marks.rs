//! Writes the marks of formatted text again, with the characters they had.

use std::cmp::Reverse;
use std::ops::Range;

use super::beside::DOLLARS;
use super::paragraph::Wanted;
use super::shown::FORMATS;

/// A link around characters that are written again.
pub(super) struct Link<'a> {
    /// All of it.
    pub source: &'a str,
    /// The mark before its text.
    pub open: &'a str,
    /// The mark after its text, with the address.
    pub close: &'a str,
    /// The marks of the formats around all of it.
    pub around: [Option<&'static str>; FORMATS],
    /// Whether its text changes. One that does not is written as it was.
    pub is_edited: bool,
}

/// What marks go around but never into: a character, inline code or a link.
struct Atom {
    source: String,
    formats: [Option<&'static str>; FORMATS],
    is_gap: bool,
}

/// The marks that make `text` inline code: `ticks`, or where the text has as many, the fewest that it has
/// not. A space keeps them apart from a tick at the edge.
pub(super) fn code_marks(text: &str, ticks: usize) -> (String, String) {
    let is_free = |count: &usize| {
        let mut runs = text.split(|character| character != '`');
        runs.all(|run| run.len() != *count)
    };
    // One of these is always free: a text has fewer kinds of runs than characters.
    let count = [ticks.max(1)].into_iter().chain(1..=text.len() + 1);
    let ticks = "`".repeat(count.into_iter().find(is_free).unwrap_or(1));
    let space = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    ([&ticks, space].concat(), [space, &ticks].concat())
}

/// The source of `characters`, with marks for their formats. `link` and `code` give what is around the
/// characters in one, by its index.
pub(super) fn write<'a>(
    characters: &[Wanted<'_>],
    link: &impl Fn(usize) -> Link<'a>,
    code: &impl Fn(usize) -> (&'a str, &'a str),
) -> String {
    let mut atoms = Vec::new();
    for run in characters.chunk_by(|a, b| a.link == b.link) {
        let Some(link) = run[0].link.map(link) else {
            push_atoms(&mut atoms, run, code);
            continue;
        };
        let around = |format: usize| {
            link.around[format].filter(|_| run.iter().all(|c| c.formats[format].is_some()))
        };
        let around: [_; FORMATS] = std::array::from_fn(around);
        let source = if link.is_edited {
            let mut inside = run.to_vec();
            for character in &mut inside {
                for (mark, around) in character.formats.iter_mut().zip(around) {
                    *mark = mark.filter(|_| around.is_none());
                }
            }
            let mut atoms = Vec::new();
            push_atoms(&mut atoms, &inside, code);
            [link.open, &join(atoms), link.close].concat()
        } else {
            link.source.to_owned()
        };
        atoms.push(Atom {
            source,
            formats: around,
            is_gap: false,
        });
    }
    join(atoms)
}

fn push_atoms<'a>(
    atoms: &mut Vec<Atom>,
    characters: &[Wanted<'_>],
    code: &impl Fn(usize) -> (&'a str, &'a str),
) {
    for run in characters.chunk_by(|a, b| a.code.is_some() && a.code == b.code) {
        let mut source: String = run.iter().map(|c| c.source.as_ref()).collect();
        if let Some((open, close)) = run[0].code.map(code) {
            source = [open, &source, close].concat();
        }
        atoms.push(Atom {
            source,
            formats: run[0].formats,
            is_gap: run[0].is_gap(),
        });
    }
}

/// Writes `atoms` with one pair of marks around each run of a mark, never one mark for another. Gaps at the edge of a run go
/// outside it, and marks close in the reverse of the order they open.
fn join(mut atoms: Vec<Atom>) -> String {
    for format in 0..FORMATS {
        for run in runs(&atoms, |atom| atom.formats[format]) {
            let mark = atoms[run.start].formats[format];
            let is_gap = |at: &usize| atoms[*at].is_gap;
            let first = run.clone().find(|at| !is_gap(at)).unwrap_or(run.end);
            let last = run
                .clone()
                .rfind(|at| !is_gap(at))
                .map_or(first, |at| at + 1);
            for at in run {
                atoms[at].formats[format] = mark.filter(|_| (first..last).contains(&at));
            }
        }
    }
    let mut out = String::new();
    let mut open: Vec<(usize, &'static str)> = Vec::new();
    for (at, atom) in atoms.iter().enumerate() {
        while open
            .iter()
            .any(|&(format, mark)| atom.formats[format] != Some(mark))
        {
            let (_, mark) = open.pop().unwrap_or_default();
            out.push_str(mark);
        }
        let mut opening: Vec<(usize, &'static str)> = (0..FORMATS)
            .filter(|format| open.iter().all(|(other, _)| other != format))
            .filter_map(|format| atom.formats[format].map(|mark| (format, mark)))
            .collect();
        // The longest one opens first, so that the others can close before it.
        opening.sort_by_key(|&(format, mark)| {
            let rest = atoms[at..].iter();
            Reverse(
                rest.take_while(|atom| atom.formats[format] == Some(mark))
                    .count(),
            )
        });
        for (format, mark) in opening {
            out.push_str(mark);
            open.push((format, mark));
        }
        out.push_str(&atom.source);
    }
    out.extend(open.iter().rev().map(|(_, mark)| *mark));
    out
}

/// Ways of giving up format around `at`, for when `characters` has no form that shows all of it. The
/// first ones give up the least.
pub(super) fn with_less_format<'a>(
    characters: &'a [Wanted<'a>],
    at: usize,
) -> impl Iterator<Item = Vec<Wanted<'a>>> {
    let start = characters[..at]
        .iter()
        .rposition(|character| !is_formatted(character))
        .map_or(0, |plain| plain + 1);
    let end = characters[at..]
        .iter()
        .position(|character| !is_formatted(character))
        .map_or(characters.len(), |plain| at + plain);
    [at..end, start..at, start..end, 0..characters.len()]
        .into_iter()
        .map(|range| without_format(characters, range))
        .fold(vec![without_punctuation(characters)], |mut ways, way| {
            ways.push(way);
            ways
        })
        .into_iter()
        .chain(with_code_joined(characters, at))
}

fn is_formatted(character: &Wanted<'_>) -> bool {
    character.formats.iter().any(Option::is_some)
}

fn without_format<'a>(characters: &[Wanted<'a>], range: Range<usize>) -> Vec<Wanted<'a>> {
    let mut out = characters.to_vec();
    for character in &mut out[range] {
        character.formats = [None; FORMATS];
    }
    out
}

/// Leaves the punctuation at the edges of formatted text out of its marks. Marks beside a letter
/// outside do not work with punctuation inside them.
fn without_punctuation<'a>(characters: &[Wanted<'a>]) -> Vec<Wanted<'a>> {
    let mut out = characters.to_vec();
    let is_sign = |c: char| c.is_ascii_punctuation() || DOLLARS.contains(&c);
    let is_edge = |character: &Wanted<'_>| {
        character.is_gap() || (character.code.is_none() && character.text.chars().all(is_sign))
    };
    for format in 0..FORMATS {
        for run in runs(&out, |character| character.formats[format]) {
            let first = run
                .clone()
                .find(|&at| !is_edge(&out[at]))
                .unwrap_or(run.end);
            let last = run
                .clone()
                .rfind(|&at| !is_edge(&out[at]))
                .map_or(first, |at| at + 1);
            for at in (run.start..first).chain(last..run.end) {
                out[at].formats[format] = None;
            }
        }
    }
    out
}

/// Makes one piece of the inline code on both sides of `at`.
fn with_code_joined<'a>(characters: &[Wanted<'a>], at: usize) -> Option<Vec<Wanted<'a>>> {
    let left = characters[..at].last()?.code?;
    let right = characters[at..].iter().find(|c| !c.is_new)?.code?;
    let mut out = characters.to_vec();
    for character in &mut out[at..] {
        if character.is_new || character.code == Some(right) {
            character.code = Some(left);
        }
    }
    Some(out)
}

/// The runs of `items` with the same mark.
fn runs<T>(items: &[T], mark: impl Fn(&T) -> Option<&'static str>) -> Vec<Range<usize>> {
    let mut at = 0;
    let mut out = Vec::new();
    for run in items.chunk_by(|a, b| mark(a) == mark(b)) {
        if mark(&run[0]).is_some() {
            out.push(at..at + run.len());
        }
        at += run.len();
    }
    out
}

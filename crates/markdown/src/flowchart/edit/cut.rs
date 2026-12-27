//! Boxes and arrows that go. What stays of a chain can be several statements.

mod needed;

use std::ops::Range;

use nagira_core::ByteRange;

use super::text::is_blank;
use super::{CodeChange, Kind, Link, Mention, apply, slice};
use crate::flowchart::{Arrow, Chart, ChartBox};
use needed::needed;

/// What stays of some statements, by their numbers.
pub(super) type Stays<'a> = Vec<(u32, Vec<Part<'a>>)>;

/// A part of a chain: some of its groups in a row with what stays of each, and the links between them.
#[derive(Clone)]
pub(super) struct Part<'a> {
    /// The number of the first group in the chain.
    first: usize,
    groups: Vec<Vec<Member<'a>>>,
    /// Its boxes are named again, so without their marks and classes.
    is_again: bool,
    /// Its only link from the marks on, up to the next box, in place of the one in the code.
    link: Option<String>,
}

/// A box in a group.
#[derive(Clone, Copy)]
struct Member<'a> {
    mention: &'a Mention,
    /// Its place in the group of the chain.
    number: usize,
}

/// A chain of the chart.
#[derive(Clone, Copy)]
struct Chain<'a> {
    statement: u32,
    groups: &'a [Vec<Mention>],
    links: &'a [Link],
}

impl<'a> Chain<'a> {
    fn new(chart: &'a Chart, statement: u32) -> Option<Self> {
        let Kind::Chain { groups, links } = &chart.statements.get(statement as usize)?.kind else {
            return None;
        };
        Some(Self {
            statement,
            groups,
            links,
        })
    }

    fn members(self, group: usize) -> Vec<Member<'a>> {
        let mentions = self.groups[group].iter().zip(0..);
        let member = |(mention, number)| Member { mention, number };
        mentions.map(member).collect()
    }

    fn part(self, groups: Range<usize>) -> Part<'a> {
        Part {
            first: groups.start,
            groups: groups.map(|group| self.members(group)).collect(),
            is_again: false,
            link: None,
        }
    }

    /// The numbers in the chart of the arrows that `part` has.
    fn arrows(self, chart: &Chart, part: &Part<'_>) -> Vec<u32> {
        let pairs = part.groups.windows(2).zip(part.first..);
        let numbers = pairs.flat_map(|(pair, link)| {
            let is_before =
                |own: &Arrow| (own.link.statement, own.link.link as usize) < (self.statement, link);
            let first = chart.arrows.partition_point(is_before);
            let row = self.groups[link + 1].len();
            pair[0].iter().flat_map(move |from| {
                pair[1]
                    .iter()
                    .map(move |to| (first + from.number * row + to.number) as u32)
            })
        });
        numbers.collect()
    }

    /// Writes `part`. All that is as before keeps its bytes.
    fn write(self, to: &mut Writer<'_>, part: &Part<'_>) {
        for (group, number) in part.groups.iter().zip(part.first..) {
            if let Some(link) = number.checked_sub(1).filter(|_| number > part.first) {
                let from = part.groups[link - part.first].last();
                let is_last = from.is_some_and(|own| own.number + 1 == self.groups[link].len());
                let is_first = group.first().is_some_and(|own| own.number == 0);
                self.write_link(to, link, [is_last, is_first], part);
            }
            for (place, member) in group.iter().enumerate() {
                if let Some(before) = place.checked_sub(1).map(|before| group[before]) {
                    let next = &self.groups[number][before.number + 1];
                    let sign = ByteRange::new(before.mention.range.end, next.range.start);
                    let text = slice(to.code, sign);
                    let is_apart = text.starts_with(is_blank) && text.ends_with(is_blank);
                    // For Mermaid an `&` right beside a name is a part of it, and beside marks an error.
                    if !part.is_again && (is_apart || before.number + 1 == member.number) {
                        to.keep(sign);
                    } else {
                        to.add(" & ");
                    }
                }
                let own = member.mention;
                to.keep(if part.is_again { own.name } else { own.range });
            }
        }
    }

    /// Writes a link with the blanks around it. For Mermaid its name is that of the arrow from the last box before it to the
    /// first one behind it, so it goes with that. A letter must not touch another one than before.
    fn write_link(
        self,
        to: &mut Writer<'_>,
        link: usize,
        [is_last, is_first]: [bool; 2],
        part: &Part<'_>,
    ) {
        let own = &self.links[link];
        let before = self.groups[link].last().map_or(0, |own| own.range.end);
        let behind = self.groups[link + 1][0].range.start;
        to.keep(ByteRange::new(before, own.range.start));
        if before == own.range.start && (part.is_again || !is_last) {
            to.add(" ");
        }
        let start = if is_last && is_first {
            own.range.start
        } else {
            own.marks.start
        };
        let is_apart = if let Some(link) = &part.link {
            to.keep(ByteRange::new(start, own.marks.start));
            to.add(link);
            link.ends_with(char::is_whitespace)
        } else {
            let range = ByteRange::new(start, behind);
            to.keep(range);
            slice(to.code, range).ends_with(char::is_whitespace)
        };
        if !is_first && !is_apart {
            to.add(" ");
        }
    }
}

/// Makes the changes from a statement to what is left of it.
struct Writer<'a> {
    code: &'a str,
    /// All before it is kept or changed.
    at: u32,
    /// What comes there.
    text: String,
    changes: Vec<CodeChange>,
}

impl Writer<'_> {
    fn add(&mut self, text: &str) {
        self.text.push_str(text);
    }

    /// Adds the source at `range`, which stays where it is if it is behind all before.
    fn keep(&mut self, range: ByteRange) {
        if range.start < self.at {
            self.text.push_str(slice(self.code, range));
        } else if range.start < range.end {
            self.change_to(range.start);
            self.at = range.end;
        }
    }

    /// Puts the text in place of the bytes up to `end`.
    fn change_to(&mut self, end: u32) {
        let range = ByteRange::new(self.at, end);
        let text = std::mem::take(&mut self.text);
        if slice(self.code, range) != text {
            self.changes.push(CodeChange { range, text });
        }
    }
}

/// The changes that leave `parts` of a statement, with `between` between them.
pub(super) fn left_of(
    code: &str,
    chart: &Chart,
    statement: u32,
    parts: &[Part<'_>],
    between: &str,
) -> Vec<CodeChange> {
    let Some(chain) = Chain::new(chart, statement) else {
        return Vec::new();
    };
    let range = chart.statements[statement as usize].range;
    let mut writer = Writer {
        code,
        at: range.start,
        text: String::new(),
        changes: Vec::new(),
    };
    for (number, part) in parts.iter().enumerate() {
        if number > 0 {
            writer.add(between);
        }
        chain.write(&mut writer, part);
    }
    writer.change_to(range.end);
    writer.changes
}

impl Part<'_> {
    /// The numbers in `chart` of its arrows, which are of this statement.
    pub(super) fn arrows(&self, chart: &Chart, statement: u32) -> Vec<u32> {
        Chain::new(chart, statement).map_or_else(Vec::new, |chain| chain.arrows(chart, self))
    }
}

/// The ways to take the box `own` out of all statements, the best first.
pub(super) fn without_box<'a>(code: &str, chart: &'a Chart, own: &ChartBox) -> Vec<Stays<'a>> {
    let mut statements: Vec<u32> = own.mentions.iter().map(|at| at.statement).collect();
    statements.dedup();
    let chains = statements
        .into_iter()
        .filter_map(|number| Chain::new(chart, number));
    let stays: Stays<'_> = chains
        .map(|chain| (chain.statement, chain.without(code, &own.name)))
        .collect();
    vec![needed(code, chart, stays.clone()), stays]
}

/// The ways to take one arrow out of its statement, the best first. The others of a list become statements of their own.
pub(super) fn without_arrow<'a>(code: &str, chart: &'a Chart, own: &Arrow) -> Vec<Stays<'a>> {
    let Some(chain) = Chain::new(chart, own.link.statement) else {
        return Vec::new();
    };
    let link = own.link.link as usize;
    let Pieces {
        before,
        others: [first, second],
        behind,
        ..
    } = chain.pieces(own);
    let others = [first, second].concat();
    let named = Part {
        first: link + 1,
        groups: vec![chain.members(link + 1)],
        is_again: true,
        link: None,
    };
    let way = |parts: [&[Part<'a>]; 4]| vec![(chain.statement, parts.concat())];
    let [before, named, behind] = [&[before], &[named], &[behind]];
    // Boxes and arrows must not change their order for this, if there is a way.
    vec![
        needed(code, chart, way([before, &others, behind, &[]])),
        needed(code, chart, way([before, behind, &others, &[]])),
        needed(code, chart, way([before, named, &others, behind])),
        way([before, behind, &others, &[]]),
    ]
}

/// The statement of the arrow `own` as several, in which it has the link that `changes` make of the one it shares. `None` if
/// they are not in that link.
pub(super) fn with_own_link<'a>(
    code: &str,
    chart: &'a Chart,
    own: &Arrow,
    changes: &[CodeChange],
) -> Option<Stays<'a>> {
    let chain = Chain::new(chart, own.link.statement)?;
    let link = own.link.link as usize;
    let start = chain.links.get(link)?.marks.start;
    let end = chain.groups.get(link + 1)?.first()?.range.start;
    let within = |own: &CodeChange| {
        let range = ByteRange::new(
            own.range.start.checked_sub(start)?,
            own.range.end.checked_sub(start)?,
        );
        let text = own.text.clone();
        Some(CodeChange { range, text })
    };
    let changes: Vec<_> = changes.iter().map(within).collect::<Option<_>>()?;
    let mut pieces = chain.pieces(own);
    pieces.own.link = Some(apply(slice(code, ByteRange::new(start, end)), &changes)?);
    let [first, second] = pieces.others;
    let parts = [
        vec![pieces.before],
        first,
        vec![pieces.own],
        second,
        vec![pieces.behind],
    ];
    Some(needed(code, chart, vec![(chain.statement, parts.concat())]))
}

/// The statement of an arrow, cut around it.
struct Pieces<'a> {
    /// All up to the boxes that it can start at.
    before: Part<'a>,
    own: Part<'a>,
    /// The arrows with the same link that are before it, and those behind it.
    others: [Vec<Part<'a>>; 2],
    /// All from the boxes on that it can end at.
    behind: Part<'a>,
}

impl<'a> Chain<'a> {
    fn pieces(self, own: &Arrow) -> Pieces<'a> {
        let link = own.link.link as usize;
        let [from, to] = own.members.map(|number| number as usize);
        let (all_from, all_to) = (self.members(link), self.members(link + 1));
        let again = |from: &[Member<'a>], to: &[Member<'a>]| Part {
            first: link,
            groups: vec![from.to_vec(), to.to_vec()],
            is_again: true,
            link: None,
        };
        let is_there = |own: &Part<'_>| own.groups.iter().all(|group| !group.is_empty());
        let own_from = &all_from[from..=from];
        let others = [
            [
                again(&all_from[..from], &all_to),
                again(own_from, &all_to[..to]),
            ],
            [
                again(own_from, &all_to[to + 1..]),
                again(&all_from[from + 1..], &all_to),
            ],
        ];
        Pieces {
            before: self.part(0..link + 1),
            own: again(own_from, &all_to[to..=to]),
            others: others.map(|parts| parts.into_iter().filter(is_there).collect()),
            behind: self.part(link + 1..self.groups.len()),
        }
    }
}

impl<'a> Chain<'a> {
    /// The parts that are left without the box `name`.
    fn without(self, code: &str, name: &str) -> Vec<Part<'a>> {
        let mut parts = Vec::new();
        let mut open: Option<Part<'_>> = None;
        for number in 0..self.groups.len() {
            let mut group = self.members(number);
            group.retain(|own| slice(code, own.mention.name) != name);
            if group.is_empty() {
                parts.extend(open.take());
            } else {
                let new = || Part {
                    first: number,
                    groups: Vec::new(),
                    is_again: false,
                    link: None,
                };
                open.get_or_insert_with(new).groups.push(group);
            }
        }
        parts.extend(open);
        parts
    }
}

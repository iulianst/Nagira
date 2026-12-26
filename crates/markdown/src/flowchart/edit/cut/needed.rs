//! Which boxes need a line of their own in what stays of a chart.

use std::collections::{HashMap, HashSet};

use super::{Part, Stays};
use crate::flowchart::edit::{Kind, Mention, slice};
use crate::flowchart::lines::keyword;
use crate::flowchart::{Chart, ChartBox, MentionAt, Shape};

/// A name, and how many of the places with it are left for what only some of them do.
struct Home<'a> {
    /// Its box. `None` for a subgraph.
    own: Option<&'a ChartBox>,
    /// The statements where these places end: the first one that names the box in another subgraph than its own, and the
    /// first `class`, `style` or `click` that Mermaid takes for it. That needs a name that is there already.
    ends: [u32; 2],
    left: [isize; 2],
    /// Where a subgraph with this name ends. From there on, Mermaid knows it without a chain.
    known_from: u32,
}

impl<'a> Home<'a> {
    fn new(chart: &Chart, own: &'a ChartBox) -> Self {
        let is_other = |at: &&MentionAt| {
            let subgraph = chart.statements[at.statement as usize].subgraph;
            subgraph.is_some() && subgraph != own.subgraph
        };
        let other = own.mentions.iter().find(is_other);
        Self {
            own: Some(own),
            ends: [other.map_or(u32::MAX, |at| at.statement), u32::MAX],
            left: [0; 2],
            known_from: u32::MAX,
        }
    }

    /// One for a subgraph with this `end`.
    fn of_subgraph(end: Option<u32>) -> Self {
        Self {
            own: None,
            ends: [0, u32::MAX],
            left: [0; 2],
            known_from: end.unwrap_or(u32::MAX),
        }
    }

    /// Counts `change` more places in `statement`. Whether none is left for something that needs one.
    fn count(&mut self, chart: &Chart, statement: u32, change: isize) -> bool {
        let own = self.own.and_then(|own| own.subgraph);
        let is_own = chart.statements[statement as usize].subgraph == own;
        let mut is_lost = false;
        for (number, left) in self.left.iter_mut().enumerate() {
            if statement < self.ends[number] && (is_own || number > 0) {
                *left += change;
                is_lost |= *left == 0;
            }
        }
        is_lost
    }
}

/// Each box by its name, when only `stays` is left of some statements. A subgraph is there too if a `class` or `click`
/// needs its name in a chain.
fn homes<'a>(code: &'a str, chart: &'a Chart, stays: &Stays<'_>) -> HashMap<&'a str, Home<'a>> {
    let boxes = chart.boxes.iter();
    let boxes = boxes.map(|own| (&*own.name, Home::new(chart, own)));
    let mut homes: HashMap<&str, Home<'_>> = boxes.collect();
    for own in &chart.subgraphs {
        if let Some(name) = own.name_in_mermaid(code) {
            let new = || Home::of_subgraph(own.end);
            homes.entry(name).or_insert_with(new);
        }
    }
    let is_whole = |number: u32| stays.binary_search_by_key(&number, |own| own.0).is_err();
    let (mut seen, mut classed) = (HashSet::new(), HashSet::new());
    for (number, statement) in (0..).zip(&chart.statements) {
        match &statement.kind {
            Kind::Chain { groups, .. } => {
                for name in groups.iter().flatten().map(|own| slice(code, own.name)) {
                    seen.insert(name);
                    let Some(home) = homes.get_mut(name) else {
                        continue;
                    };
                    if is_whole(number) {
                        home.count(chart, number, 1);
                    }
                    // If no chain names a subgraph before such a line but one does behind it, its class is lost.
                    if home.ends[1] < number {
                        classed.insert(name);
                    }
                }
            }
            Kind::Names(names) => {
                // It makes the name of a subgraph itself.
                let is_style = keyword(slice(code, statement.range)) == "style";
                for name in names.iter().map(|name| slice(code, *name)) {
                    if let Some(home) = homes.get_mut(name)
                        && seen.contains(name)
                        && number < home.ends[1]
                        && !(is_style && home.own.is_none())
                    {
                        home.ends[1] = number;
                        if number < home.known_from {
                            classed.insert(name);
                        }
                    }
                    // Behind such a line, a `style` takes the class away as a chain does.
                    if is_style && homes.get(name).is_some_and(|home| home.ends[1] < number) {
                        classed.insert(name);
                    }
                }
            }
            _ => {}
        }
    }
    homes.retain(|name, home| home.own.is_some() || classed.contains(name));
    for (statement, parts) in stays {
        for member in parts.iter().flat_map(|part| part.groups.iter().flatten()) {
            if let Some(home) = homes.get_mut(slice(code, member.mention.name)) {
                home.count(chart, *statement, 1);
            }
        }
    }
    homes
}

/// `stays` without the boxes on lines of their own that are not needed: the rest of the chart says the same of them, and
/// names the boxes in the same order.
pub(super) fn needed<'a>(code: &str, chart: &Chart, mut stays: Stays<'a>) -> Stays<'a> {
    let mut homes = homes(code, chart, &stays);
    let all = names(code, chart, &stays, &homes);
    let mut placed = placed(chart, &all);
    // The order here, and that of Mermaid, where a `style` names a box too.
    let mut orders = [false, true].map(|has_styles| Order::new(chart, &all, has_styles));
    // The last line of a box goes first, so that the others keep their place.
    let mut end = all.len();
    for (statement, parts) in stays.iter_mut().rev() {
        let around = chart.statements[*statement as usize].subgraph;
        let start = all.partition_point(|own| own.statement <= *statement);
        for order in &mut orders {
            order.add(start, &all[start..end]);
        }
        end = start;
        for part in std::mem::take(parts).into_iter().rev() {
            let start = end - part.groups.iter().map(Vec::len).sum::<usize>();
            let own = &all[start..end];
            end = start;
            if own.iter().any(|own| !own.can_go)
                || orders.iter().any(|order| order.needs(start, own))
                || own.iter().any(|own| {
                    is_moved(code, chart, own.name, around) && !placed.contains(&(own.name, around))
                })
                || is_last_home(chart, &mut homes, *statement, own)
            {
                for order in &mut orders {
                    order.add(start, own);
                }
                placed.extend(own.iter().map(|own| (own.name, around)));
                parts.push(part);
            }
        }
        parts.reverse();
    }
    stays
}

/// Whether `part` of `statement` is a line of boxes alone, and none of them says something there that no other place does.
fn can_go(code: &str, homes: &HashMap<&str, Home<'_>>, statement: u32, part: &Part<'_>) -> bool {
    let [group] = &part.groups[..] else {
        return false;
    };
    !group.iter().any(|own| {
        let at = MentionAt {
            statement,
            group: part.first as u32,
            member: own.number as u32,
        };
        let home = homes.get(slice(code, own.mention.name));
        says_more(home.and_then(|home| home.own), own.mention, at)
    })
}

/// Takes the names `own` in `statement` out of the count of `homes`, unless one of them is needed there. Whether it is.
fn is_last_home(
    chart: &Chart,
    homes: &mut HashMap<&str, Home<'_>>,
    statement: u32,
    own: &[Named<'_>],
) -> bool {
    let mut count = |change: isize| {
        let mut is_lost = false;
        for name in own.iter().map(|own| own.name) {
            if let Some(home) = homes.get_mut(name) {
                is_lost |= home.count(chart, statement, change);
            }
        }
        is_lost
    };
    let is_needed = count(-1);
    if is_needed {
        count(1);
    }
    is_needed
}

/// The order in which what stays names the boxes. It is asked from the end on.
struct Order<'a> {
    /// Whether a `style` names a box too.
    has_styles: bool,
    /// The place of the first name of each box.
    firsts: HashMap<&'a str, usize>,
    /// The place of the next one, behind the part that is asked for.
    next: HashMap<&'a str, usize>,
}

impl<'a> Order<'a> {
    fn new(chart: &Chart, all: &[Named<'a>], has_styles: bool) -> Self {
        let boxes = chart.boxes.iter();
        let boxes: HashMap<&str, bool> = boxes.map(|own| (&*own.name, !own.is_subgraph)).collect();
        let in_chains = all.iter().filter(|own| !own.is_style);
        let in_chains: HashSet<&str> = in_chains.map(|own| own.name).collect();
        // One that no chain names is a box for Mermaid alone, but not if it is the one that goes.
        let is_box = |own: &Named<'_>| match boxes.get(own.name) {
            Some(is_box) => *is_box && in_chains.contains(own.name),
            None => own.is_style,
        };
        let named = all.iter().enumerate().rev();
        let named = named.filter(|(_, own)| (has_styles || !own.is_style) && is_box(own));
        Self {
            has_styles,
            firsts: named.map(|(at, own)| (own.name, at)).collect(),
            next: HashMap::new(),
        }
    }

    /// The names `own` from place `start` on stay.
    fn add(&mut self, start: usize, own: &[Named<'a>]) {
        for (at, own) in own.iter().enumerate().rev() {
            if (self.has_styles || !own.is_style) && self.firsts.contains_key(own.name) {
                self.next.insert(own.name, start + at);
            }
        }
    }

    /// Whether the boxes would be in another order without the names `own` from place `start` on.
    fn needs(&self, start: usize, own: &[Named<'_>]) -> bool {
        let is_new = |name: &str| self.firsts.get(name).is_some_and(|first| *first >= start);
        let mut new: Vec<&str> = Vec::new();
        for name in own.iter().map(|own| own.name) {
            if is_new(name) && !new.contains(&name) {
                new.push(name);
            }
        }
        if new.is_empty() {
            return false;
        }
        let next = self.next.iter().filter(|(name, _)| is_new(name));
        let mut next: Vec<(usize, &str)> = next.map(|(name, at)| (*at, *name)).collect();
        next.sort_unstable();
        !next.iter().map(|own| own.1).take(new.len()).eq(new)
    }
}

/// A name in what stays.
struct Named<'a> {
    name: &'a str,
    statement: u32,
    /// Whether its part [`can_go`].
    can_go: bool,
    /// Whether it is in a `style` and not in a chain.
    is_style: bool,
}

/// All names in what stays, in order. Those in a `style` are there too, but not those of subgraphs.
fn names<'a>(
    code: &'a str,
    chart: &Chart,
    stays: &Stays<'_>,
    homes: &HashMap<&str, Home<'_>>,
) -> Vec<Named<'a>> {
    let subgraphs = chart.named_subgraphs(code);
    let mut all = Vec::new();
    for (statement, own) in (0..).zip(&chart.statements) {
        let groups = match &own.kind {
            Kind::Chain { groups, .. } => groups,
            Kind::Names(names) => {
                // More names are one box for Mermaid, with another name.
                if let [name] = names[..]
                    && let name = slice(code, name)
                    && keyword(slice(code, own.range)) == "style"
                    && !subgraphs.contains_key(name)
                {
                    all.push(Named {
                        name,
                        statement,
                        can_go: false,
                        is_style: true,
                    });
                }
                continue;
            }
            _ => continue,
        };
        let named = |own: &Mention, can_go| Named {
            name: slice(code, own.name),
            statement,
            can_go,
            is_style: false,
        };
        match stays.binary_search_by_key(&statement, |own| own.0) {
            Ok(at) => {
                for part in &stays[at].1 {
                    let can_go = can_go(code, homes, statement, part);
                    let members = part.groups.iter().flatten();
                    all.extend(members.map(|own| named(own.mention, can_go)));
                }
            }
            Err(_) => all.extend(groups.iter().flatten().map(|own| named(own, false))),
        }
    }
    all
}

/// The names in `all` with the subgraph around each. Not those in parts that can go.
fn placed<'a>(chart: &Chart, all: &[Named<'a>]) -> HashSet<(&'a str, Option<u32>)> {
    let named = all.iter().filter(|own| !own.can_go && !own.is_style);
    named
        .map(|own| (own.name, chart.statements[own.statement as usize].subgraph))
        .collect()
}

/// Whether the mention `own` at `at` says something of `home` that no other does. That is `None` for a subgraph.
fn says_more(home: Option<&ChartBox>, own: &Mention, at: MentionAt) -> bool {
    let is_last = |home: &ChartBox| {
        let text_at = home.text_at.map(|(at, _)| at);
        home.marks == Some(at) || text_at == Some(at)
    };
    // For Mermaid `@{ }` changes only what is in it, and the rest is said before.
    let is_added_to = own.marks.as_ref().is_some_and(|marks| {
        let last = home.map(|home| &home.shape);
        let mut shapes = [Some(&marks.shape), last].into_iter().flatten();
        shapes.any(|shape| matches!(shape, Shape::Named(_)))
    });
    own.class.is_some() || is_added_to || home.is_some_and(is_last)
}

/// Whether Mermaid puts the subgraph `name` into the one `around` this place, though its lines are elsewhere.
fn is_moved(code: &str, chart: &Chart, name: &str, around: Option<u32>) -> bool {
    let mut subgraphs = (0..).zip(&chart.subgraphs);
    around.is_some()
        && subgraphs.any(|(number, own)| {
            own.name_in_mermaid(code) == Some(name)
                && own.parent != around
                && around != Some(number)
        })
}

//! From statements to boxes, arrows and subgraphs, within the limits.

use std::collections::{HashMap, HashSet};

use nagira_core::ByteRange;

use super::label::{Site, shown};
use super::lines::{Span, statements};
use super::open::{is_in_tag, is_open};
use super::statement::{self, Kind, Link, Mention, Statement};
use super::{
    Arrow, Chart, ChartBox, Direction, End, Header, Limits, LinkAt, MentionAt, Shape, Subgraph,
    Unread,
};

/// A chart that is being read.
pub(super) struct Builder<'a> {
    code: &'a str,
    limits: &'a Limits,
    /// Where the last line starts, and whether that is in a tag.
    read: (usize, bool),
    direction: Direction,
    statements: Vec<Statement>,
    boxes: Vec<ChartBox>,
    /// The number of each box by its name.
    names: HashMap<&'a str, u32>,
    arrows: Vec<Arrow>,
    link_names: HashSet<&'a str>,
    subgraphs: Vec<Subgraph>,
    /// The subgraphs that have no `end` yet, the innermost last.
    open: Vec<u32>,
    unknown_lines: Vec<u32>,
}

impl<'a> Builder<'a> {
    pub(super) fn new(code: &'a str, limits: &'a Limits, direction: Option<Direction>) -> Self {
        Self {
            code,
            limits,
            read: (0, false),
            direction: direction.unwrap_or(Direction::Down),
            statements: Vec::new(),
            boxes: Vec::new(),
            names: HashMap::new(),
            arrows: Vec::new(),
            link_names: HashSet::new(),
            subgraphs: Vec::new(),
            open: Vec::new(),
            unknown_lines: Vec::new(),
        }
    }

    /// Something in this line is not understood.
    pub(super) fn unknown(&mut self, line: u32) {
        if self.unknown_lines.last() != Some(&line) {
            self.unknown_lines.push(line);
        }
    }

    /// Reads a line of the chart. `next` is the text of the one behind it.
    pub(super) fn line(&mut self, number: u32, line: Span<'a>, next: &str) -> Result<(), Unread> {
        let statements = statements(line);
        // Mermaid looks for tags before it leaves comments out.
        let (start, is_in) = self.read;
        self.read = (line.start, is_in_tag(&self.code[start..line.start], is_in));
        if is_open(line, &statements, next, self.read.1) {
            return Err(Unread::Open(number));
        }
        for own in statements {
            let kind = statement::read(own, &self.link_names).map_err(|_| Unread::Open(number))?;
            self.add(own.range(), kind, number)?;
        }
        Ok(())
    }

    fn add(&mut self, range: ByteRange, mut kind: Kind, line: u32) -> Result<(), Unread> {
        let mut subgraph = self.open.last().copied();
        match &kind {
            Kind::Chain { groups, links } => self.add_chain(groups, links)?,
            Kind::Subgraph { name, title } => self.add_subgraph(*name, *title)?,
            Kind::End => match self.open.pop() {
                Some(own) => {
                    let own = &mut self.subgraphs[own as usize];
                    own.end = Some(self.statements.len() as u32);
                    subgraph = own.parent;
                }
                None => kind = Kind::Unknown,
            },
            Kind::Direction(_, direction) => match subgraph {
                Some(own) => self.subgraphs[own as usize].direction = Some(*direction),
                None if self.arrows.is_empty() => self.direction = *direction,
                None => {}
            },
            _ => {}
        }
        if kind == Kind::Unknown {
            self.unknown(line);
        }
        self.statements.push(Statement {
            range,
            kind,
            subgraph,
        });
        Ok(())
    }

    /// Fails if `more` boxes, arrows or subgraphs are too many. Asked before they are made.
    fn count(&self, more: usize) -> Result<(), Unread> {
        let items = self.boxes.len() + self.arrows.len() + self.subgraphs.len();
        if items + more > self.limits.items {
            return Err(Unread::TooLarge);
        }
        Ok(())
    }

    fn add_subgraph(&mut self, name: Option<ByteRange>, title: ByteRange) -> Result<(), Unread> {
        self.count(1)?;
        if self.open.len() >= self.limits.depth {
            return Err(Unread::TooLarge);
        }
        self.subgraphs.push(Subgraph {
            name: name.map(|name| self.text(name).to_owned()),
            title,
            parent: self.open.last().copied(),
            direction: None,
            start: self.statements.len() as u32,
            end: None,
        });
        self.open.push(self.subgraphs.len() as u32 - 1);
        Ok(())
    }

    fn add_chain(&mut self, groups: &[Vec<Mention>], links: &[Link]) -> Result<(), Unread> {
        let statement = self.statements.len() as u32;
        let mut numbers = Vec::with_capacity(groups.len());
        for (group, mentions) in (0..).zip(groups) {
            let mut members = Vec::with_capacity(mentions.len());
            for (member, mention) in (0..).zip(mentions) {
                let at = MentionAt {
                    statement,
                    group,
                    member,
                };
                members.push(self.add_mention(mention, at)?);
            }
            numbers.push(members);
        }
        for ((number, link), pair) in (0..).zip(links).zip(numbers.windows(2)) {
            let [from, to] = pair else { continue };
            self.count(from.len() * to.len())?;
            let at = LinkAt {
                statement,
                link: number,
            };
            self.add_arrows(link, at, from, to);
        }
        let names = links.iter().filter_map(|link| link.name);
        let names: Vec<&str> = names.map(|name| self.text(name)).collect();
        self.link_names.extend(names);
        Ok(())
    }

    /// The number of the box that `mention` names.
    fn add_mention(&mut self, mention: &Mention, at: MentionAt) -> Result<u32, Unread> {
        let name = self.text(mention.name);
        let number = match self.names.get(name) {
            Some(&number) => number,
            None => self.add_box(name, mention.name)?,
        };
        let marks = mention.marks.as_ref();
        let text = marks.and_then(|marks| marks.text);
        let site = marks.map_or(Site::Marks, |marks| marks.shape.site());
        let shown = text.map(|range| shown(self.text(range), site));
        let own = &mut self.boxes[number as usize];
        own.mentions.push(at);
        own.subgraph = own.subgraph.or(self.open.last().copied());
        if let Some(marks) = &mention.marks {
            own.shape = marks.shape.clone();
            own.has_picture = marks.has_picture;
            own.marks = Some(at);
        }
        if let (Some(range), Some(shown)) = (text, shown) {
            own.text = shown;
            own.text_at = Some((at, range));
        }
        Ok(number)
    }

    fn add_box(&mut self, name: &'a str, name_at: ByteRange) -> Result<u32, Unread> {
        self.count(1)?;
        let number = self.boxes.len() as u32;
        self.boxes.push(ChartBox {
            name: name.to_owned(),
            text: name.to_owned(),
            shape: Shape::Rectangle,
            subgraph: None,
            mentions: Vec::new(),
            marks: None,
            text_at: None,
            name_at,
            has_picture: false,
            is_subgraph: false,
        });
        self.names.insert(name, number);
        Ok(number)
    }

    /// An arrow from each box of a group to each of the next.
    fn add_arrows(&mut self, link: &Link, at: LinkAt, from: &[u32], to: &[u32]) {
        let texts = [link.bars, link.inner].into_iter().flatten();
        let text = texts
            .map(|text| (shown(self.text(text.text), Site::Marks), text.text))
            .find(|(shown, _)| !shown.is_empty());
        let place = text.as_ref().map_or(link.marks, |(_, range)| *range);
        for (from_member, &from) in (0..).zip(from) {
            for (to_member, &to) in (0..).zip(to) {
                self.arrows.push(Arrow {
                    from: End::Box(from),
                    to: End::Box(to),
                    text: text.as_ref().map(|(shown, _)| shown.clone()),
                    kind: link.kind,
                    link: at,
                    members: [from_member, to_member],
                    place,
                });
            }
        }
    }

    fn text(&self, range: ByteRange) -> &'a str {
        &self.code[range.start as usize..range.end as usize]
    }

    pub(super) fn finish(mut self, header: Header) -> Chart {
        self.end_at_subgraphs();
        Chart {
            header,
            statements: self.statements,
            boxes: self.boxes,
            arrows: self.arrows,
            subgraphs: self.subgraphs,
            direction: self.direction,
            unknown_lines: self.unknown_lines,
        }
    }

    /// A box without marks that has the name of a subgraph stands for that subgraph, and arrows to it end there. If a
    /// subgraph with this name has no box, the box stays.
    fn end_at_subgraphs(&mut self) {
        let mut stands_for: Vec<Option<u32>> = vec![None; self.boxes.len()];
        let mut with_name = Vec::new();
        for (number, subgraph) in (0..).zip(&self.subgraphs) {
            let name = subgraph.name.as_deref();
            let Some(&own) = name.and_then(|name| self.names.get(name)) else {
                continue;
            };
            if self.boxes[own as usize].marks.is_none() {
                // The last subgraph with the name counts.
                stands_for[own as usize] = Some(number);
                with_name.push((number, own));
            }
        }
        let has_box = self.subgraphs_with_a_box(&stands_for);
        for (number, own) in with_name {
            if !has_box[number as usize] {
                stands_for[own as usize] = None;
                self.boxes[own as usize].is_subgraph = true;
            }
        }
        self.leave_out(&stands_for);
    }

    /// Which subgraphs have a box, also deeper in, that stands for no subgraph.
    fn subgraphs_with_a_box(&self, stands_for: &[Option<u32>]) -> Vec<bool> {
        let mut has_box = vec![false; self.subgraphs.len()];
        for (own, stands_for) in self.boxes.iter().zip(stands_for) {
            let mut around = own.subgraph.filter(|_| stands_for.is_none());
            while let Some(number) = around {
                has_box[number as usize] = true;
                around = self.subgraphs[number as usize].parent;
            }
        }
        has_box
    }

    /// Takes out each box that stands for a subgraph, and counts the others again.
    fn leave_out(&mut self, stands_for: &[Option<u32>]) {
        let mut kept = 0;
        let ends: Vec<End> = stands_for
            .iter()
            .map(|stands_for| {
                stands_for.map_or_else(
                    || {
                        kept += 1;
                        End::Box(kept - 1)
                    },
                    End::Subgraph,
                )
            })
            .collect();
        for end in self
            .arrows
            .iter_mut()
            .flat_map(|own| [&mut own.from, &mut own.to])
        {
            if let End::Box(number) = *end {
                *end = ends[number as usize];
            }
        }
        let mut stands_for = stands_for.iter();
        self.boxes
            .retain(|_| stands_for.next().is_none_or(Option::is_none));
    }
}

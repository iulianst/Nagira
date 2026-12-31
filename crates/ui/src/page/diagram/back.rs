//! Comes back to a part of a flowchart, and to its open text, after an undo and after a change on disk.

use nagira_core::history::Change;
use nagira_markdown::Piece;
use nagira_markdown::code_of;
use nagira_markdown::flowchart::{Chart, ChartPart, read};

use super::typing::{Shown, shows_same};
use crate::diagrams::{LIMITS, end_name};
use crate::page::Page;

/// What a part is called. Its number can be another one after a change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum PartName {
    Box(String),
    /// Its number, and the names of its ends.
    Arrow(u32, [Option<Box<str>>; 2]),
}

/// The number and the text of an arrow.
type AlikeArrow = (u32, Option<String>);

/// The part that was selected.
pub(crate) struct LastPart {
    name: PartName,
    /// The visit of the caret to its diagram, since parts of two diagrams can have the same name.
    visit: u64,
    /// How many boxes and arrows the diagram has. If one comes or goes, another arrow can get the name.
    count: usize,
    /// The arrows of it with the same ends, if it is an arrow.
    alike: Vec<AlikeArrow>,
    /// What its field showed, if its text was open.
    open: Option<Shown>,
}

/// Which diagram of a document the caret is in.
struct DiagramPlace {
    /// Where its code starts and ends.
    start: usize,
    end: usize,
    /// How many diagrams are above it, and how many there are.
    above: usize,
    count: usize,
}

impl DiagramPlace {
    /// Whether `now` is surely the same diagram after `old` became `new` on the disk. The caret keeps its place in the
    /// bytes, where another one can be now. It is the same one if nothing in its code changed, or if it has the same place
    /// among as many diagrams.
    fn is_still(&self, now: &Self, old: &str, new: &str) -> bool {
        let Some(change) = Change::between(old, new, 0) else {
            return now.start == self.start;
        };
        let end = change.at + change.old.len();
        if self.end <= change.at {
            now.start == self.start
        } else if end <= self.start {
            now.start == self.start - end + change.at + change.new.len()
        } else {
            (now.above, now.count) == (self.above, self.count)
        }
    }
}

impl PartName {
    fn of(chart: &Chart, part: ChartPart) -> Option<Self> {
        match part {
            ChartPart::Box(number) => {
                let own = chart.boxes().get(number as usize)?;
                Some(Self::Box(own.name.clone()))
            }
            ChartPart::Arrow(number) => {
                let own = chart.arrows().get(number as usize)?;
                let ends = [own.from, own.to].map(|end| end_name(chart, end));
                Some(Self::Arrow(number, ends))
            }
        }
    }

    /// The part of `chart` with this name.
    fn find(&self, chart: &Chart) -> Option<ChartPart> {
        let part = match self {
            Self::Box(name) => {
                let at = chart.boxes().iter().position(|own| own.name == *name)?;
                ChartPart::Box(at as u32)
            }
            Self::Arrow(number, _) => ChartPart::Arrow(*number),
        };
        (Self::of(chart, part).as_ref() == Some(self)).then_some(part)
    }

    /// The arrows of `chart` between the same ends as this one, with itself. A box has none.
    fn alike(&self, chart: &Chart) -> Vec<AlikeArrow> {
        let Self::Arrow(_, own) = self else {
            return Vec::new();
        };
        (0..)
            .zip(chart.arrows())
            .filter(|(_, arrow)| [arrow.from, arrow.to].map(|end| end_name(chart, end)) == *own)
            .map(|(number, arrow)| (number, arrow.text.clone()))
            .collect()
    }
}

impl Page {
    /// The part that is selected.
    pub(crate) fn last_part(&self, text: &str) -> Option<LastPart> {
        let own = self.own_part()?;
        let chart = self.chart_of(text, own.piece)?;
        let name = PartName::of(&chart, own.part)?;
        Some(LastPart {
            alike: name.alike(&chart),
            name,
            visit: self.visit,
            count: chart.parts().count(),
            open: self.open_shown(),
        })
    }

    fn chart_of(&self, text: &str, piece: usize) -> Option<Chart> {
        read(&code_of(text, &self.split.pieces, piece), &LIMITS).ok()
    }

    /// After an undo or redo that selected a part. If the text of that part was open before, it is open again, with what
    /// `shown` says of that time. The caret is at its end if nothing is said, or if the edit had replaced all of it.
    pub(in crate::page) fn stay_open(
        &mut self,
        text: &str,
        last: Option<&LastPart>,
        shown: Option<Shown>,
    ) {
        let is_same = |last: &LastPart| {
            let is_there = |now: LastPart| {
                (&now.name, now.visit, now.count) == (&last.name, last.visit, last.count)
            };
            last.open.is_some() && self.last_part(text).is_some_and(is_there)
        };
        if last.is_some_and(is_same) {
            self.open_again(text, shown.filter(|shown| !shown.is_all_selected()));
        }
    }

    fn diagram_place(&self, text: &str) -> Option<DiagramPlace> {
        let here = self.diagram_here(text)?;
        let count = |pieces: &[Piece]| pieces.iter().filter(|own| own.is_diagram(text)).count();
        let pieces = &self.split.pieces;
        Some(DiagramPlace {
            start: pieces[here].content.start as usize,
            end: pieces[here].content.end as usize,
            above: count(&pieces[..here]),
            count: count(pieces),
        })
    }

    /// Selects the part again that `earlier` had, the page of the text `old`, after the document was read from the disk
    /// anew. It is looked for in the diagram with the caret, if that is the same one.
    pub(crate) fn find_last_part(&mut self, text: &str, earlier: &Self, old: &str) {
        let Some(last) = earlier.last_part(old) else {
            return;
        };
        let part = || {
            let place = earlier.diagram_place(old)?;
            if !place.is_still(&self.diagram_place(text)?, old, text) {
                return None;
            }
            let piece = self.diagram_here(text)?;
            let chart = self.chart_of(text, piece)?;
            let part = last.name.find(&chart)?;
            // Among several arrows between the same ends, it is surely the same one only if all of them are as they were.
            let alike = last.name.alike(&chart);
            let is_only = last.alike.len() <= 1 && alike.len() <= 1;
            (is_only || alike == last.alike).then_some((self.ids[piece], part))
        };
        let Some((id, part)) = part() else {
            return;
        };
        self.select_part(text, id, part);
        if let Some(shown) = last.open {
            self.open_again(text, Some(shown));
        }
    }

    /// Opens the text of the selected part with what was `shown`, if that has only blanks more than its text.
    fn open_again(&mut self, text: &str, shown: Option<Shown>) {
        let Some(own) = self.own_part().and_then(|own| self.text_of_part(text, own)) else {
            return;
        };
        let shown = shown.filter(|shown| shows_same(&own, &shown.text));
        self.show_text(&shown.unwrap_or_else(|| Shown::at_end(own)));
    }
}

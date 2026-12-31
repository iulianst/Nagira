//! Goes from one part of a flowchart to another with the keys.

use nagira_core::BlockId;
use nagira_markdown::code_of;
use nagira_markdown::flowchart::{Chart, ChartPart, read};
use rune::Tx;

use super::actions::number_of;
use super::draw::{drawn_part, top_of};
use super::find::{Side, middle_of, nearest};
use crate::State;
use crate::diagrams::{LIMITS, Places, Seen};

/// The flowchart with the caret, and the drawing in which it is seen.
struct OwnChart {
    id: BlockId,
    chart: Chart,
    seen: Seen,
}

impl OwnChart {
    fn places(&self) -> Option<&Places> {
        self.seen.picture.places.as_ref()
    }

    /// The part of the drawing that is `part`. `None` if it is not seen.
    fn drawn(&self, part: ChartPart) -> Option<ChartPart> {
        let drawn = drawn_part(&self.seen, part, &self.chart)?;
        top_of(self.places()?, drawn).map(|_| drawn)
    }
}

impl State {
    /// Selects the first box of the flowchart with the caret. Returns whether there is one.
    pub(super) fn enter_diagram(&mut self, tx: &mut Tx) -> bool {
        let Some(own) = self.own_chart() else {
            return false;
        };
        let mut boxes = own
            .chart
            .parts()
            .filter(|part| matches!(part, ChartPart::Box(_)));
        let first = boxes.find(|part| own.drawn(*part).is_some());
        if let Some(first) = first {
            self.go_to_part(own.id, first, tx);
        }
        first.is_some()
    }

    /// Selects the part behind the selected one, or the one before it. Past the last and the first one the caret goes on
    /// the diagram.
    pub(super) fn go_to_next_part(&mut self, forward: bool, tx: &mut Tx) {
        let Some((own, part)) = self.own_chart().zip(self.selected_part()) else {
            return;
        };
        let parts: Vec<_> = own.chart.parts().collect();
        // The selected one is not among them if it is a line that draws nothing and has just lost its text.
        let is_seen = |part: &&ChartPart| own.drawn(**part).is_some();
        let next = if forward {
            let behind = parts.partition_point(|other| *other <= part);
            parts[behind..].iter().find(is_seen)
        } else {
            let before = parts.partition_point(|other| *other < part);
            parts[..before].iter().rfind(is_seen)
        };
        if let Some(next) = next {
            self.go_to_part(own.id, *next, tx);
        } else {
            self.go_on_diagram(tx);
        }
    }

    /// Goes from the selected part to its diagram, and scrolls to that if it is far out of view.
    pub(super) fn go_on_diagram(&mut self, tx: &mut Tx) {
        // Whether the field of the part is built tells whether the row is. That of the diagram is not there yet.
        self.reveal_page_caret(tx);
        self.on_page(|page, doc| {
            doc.end_run();
            page.leave_part(doc.text())
        });
    }

    /// Selects the nearest box on that side of the selected part, if there is one.
    pub(super) fn go_to_side(&mut self, side: Side, tx: &mut Tx) {
        let next = || {
            let (own, part) = self.own_chart().zip(self.selected_part())?;
            let places = own.places()?;
            let from = middle_of(places, own.drawn(part)?)?;
            let number = |name: &str| number_of(&own.chart, name);
            let name = nearest(places, from, Some(side), |name| number(name).is_some())?;
            Some((own.id, ChartPart::Box(number(name)?)))
        };
        if let Some((id, part)) = next() {
            self.go_to_part(id, part, tx);
        }
    }

    fn selected_part(&self) -> Option<ChartPart> {
        Some(self.page.as_ref()?.own_part()?.part)
    }

    /// `None` as well if it has a fault, or no drawing. Nobody would see what is selected then.
    fn own_chart(&self) -> Option<OwnChart> {
        let (page, doc) = self.page.as_ref().zip(self.doc.as_ref())?;
        let piece = page.diagram_here(doc.text())?;
        let code = code_of(doc.text(), &page.split.pieces, piece);
        let seen = self.diagrams.seen(self.diagram_owner(), &code)?;
        let chart = read(&code, &LIMITS).ok()?;
        let id = page.ids[piece];
        (seen.failure.is_none()).then_some(OwnChart { id, chart, seen })
    }

    fn go_to_part(&mut self, id: BlockId, part: ChartPart, tx: &mut Tx) {
        self.on_page(|page, doc| {
            doc.end_run();
            page.select_part(doc.text(), id, part);
            page.part.is_awaited = true;
        });
        self.reveal_part(tx);
    }
}

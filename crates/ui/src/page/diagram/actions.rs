//! What is done with a part of a flowchart that is selected. [`Page::act`] is the only way from the page into a chart.

use std::time::Duration;

use nagira_core::BlockId;
use nagira_core::history::StepKind;
use nagira_i18n::{Localizer, Message};
use nagira_markdown::code_of;
use nagira_markdown::edit::{Fenced, Spot};
use nagira_markdown::flowchart::{
    Action, Changed, Chart, ChartPart, End, Refused, Unread, change, first_box, read,
};
use rune::{LiveRegion, Tx};

use super::PartPlace;
use super::draw::{part_in, part_key, top_of};
use super::find::{middle_of, nearest};
use super::note::Refusal;
use crate::State;
use crate::diagrams::{LIMITS, Seen, allows, emptiness};
use crate::document::Document;
use crate::page::{Page, Where};

/// A part that is gone, by what it showed.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Deleted {
    Box(String),
    Arrow { from: String, to: String },
}

impl Deleted {
    /// `None` if the chart has no such part.
    fn of(code: &str, chart: &Chart, part: ChartPart) -> Option<Self> {
        let of_box = |number: u32| Some(chart.boxes().get(number as usize)?.text.clone());
        let end = |end: End| match end {
            End::Box(number) => of_box(number),
            End::Subgraph(number) => {
                let title = chart.subgraphs().get(number as usize)?.title;
                Some(code[title.start as usize..title.end as usize].to_owned())
            }
        };
        match part {
            ChartPart::Box(number) => Some(Self::Box(of_box(number)?)),
            ChartPart::Arrow(number) => {
                let arrow = chart.arrows().get(number as usize)?;
                Some(Self::Arrow {
                    from: end(arrow.from)?,
                    to: end(arrow.to)?,
                })
            }
        }
    }

    /// What is told of it.
    fn text(&self, localizer: &Localizer) -> String {
        match self {
            Self::Box(name) => localizer.text_with(Message::DeletedBox, &[("name", name)]),
            Self::Arrow { from, to } => {
                localizer.text_with(Message::DeletedArrow, &[("from", from), ("to", to)])
            }
        }
    }
}

/// Makes the first box of the diagram `id`, which has nothing to draw, once the text being composed is written.
pub(in crate::page) fn begin_chart(s: &mut State, tx: &mut Tx, id: BlockId) {
    s.when_written(tx, move |s, tx| {
        let is_empty = s.on_page(|page, doc| {
            let text = doc.text();
            let pieces = &page.split.pieces;
            // Since the press, another one can have made the box, or the file can have changed on the disk.
            let piece = page.ids.iter().position(|other| *other == id);
            let piece = piece.filter(|piece| {
                pieces[*piece].is_diagram(text)
                    && emptiness(&code_of(text, pieces, *piece)).is_some()
            });
            if let Some(piece) = piece {
                page.go_into(text, piece, true);
                page.take_focus();
            }
            piece.is_some()
        });
        if is_empty == Some(true) {
            s.new_box(tx);
        }
    });
}

/// Makes a new box behind `part` of the diagram `id`, which has a plus, once the text being composed is written.
pub(in crate::page) fn go_on_from(s: &mut State, tx: &mut Tx, id: BlockId, part: ChartPart) {
    s.when_written(tx, move |s, tx| {
        let is_own = s.on_page(|page, _| {
            // Since the press, another one can have made the box, or the file can have changed on the disk.
            let own = page.own_part();
            let is_own = own.is_some_and(|own| own.part == part && page.ids[own.piece] == id);
            if is_own {
                page.take_focus();
            }
            is_own
        });
        if is_own == Some(true) {
            s.new_box(tx);
        }
    });
}

impl State {
    /// Deletes the part that is selected, for a new press of a key or from the menu. Then the nearest box that is left is selected.
    pub(in crate::page) fn delete_part(&mut self, tx: &mut Tx) {
        let seen = self.seen_part();
        let deleted = self.on_page(|page, doc| {
            // What the key repeats while it is held is not for the next part.
            page.is_press_spent = true;
            let seen = seen.as_ref()?;
            let kind = match page.own_part()?.part {
                ChartPart::Box(_) => StepKind::DeleteBox,
                ChartPart::Arrow(_) => StepKind::DeleteArrow,
            };
            doc.end_run();
            let deleted = page.recorded(doc, kind, |page, doc| page.delete_own_part(doc, seen));
            doc.end_run();
            page.part.refused = deleted.as_ref().err().copied().map(Refusal::Delete);
            deleted.ok()
        });
        self.tell_made(deleted.flatten().map(|own| own.text(&self.localizer)), tx);
    }

    /// Makes a new box in the diagram with the caret, for a new press of a key or from the menu. If a box is selected, an arrow goes from it
    /// to the new one, which is selected then.
    pub(in crate::page) fn new_box(&mut self, tx: &mut Tx) {
        let takes_box = self.takes_new_box();
        let made = self.on_page(|page, doc| {
            if !takes_box {
                return false;
            }
            let action = match page.own_part().map(|own| own.part) {
                Some(ChartPart::Box(from)) => Action::NewFrom(from),
                Some(ChartPart::Arrow(_)) | None => Action::NewAlone,
            };
            doc.end_run();
            let made = page.recorded(doc, StepKind::NewBox, |page, doc| {
                page.act(doc, &action, |_, changed| changed.part)
            });
            doc.end_run();
            page.part.refused = made.err().map(Refusal::New);
            if made.is_ok() {
                page.mark_new();
            }
            made.is_ok()
        });
        let text = || self.localizer.text(Message::NewBox);
        self.tell_made((made == Some(true)).then(text), tx);
    }

    /// Whether the diagram with the caret has a drawing in which its parts can be selected, or nothing to draw yet.
    pub(in crate::page) fn takes_new_box(&self) -> bool {
        let takes = || {
            let (page, doc) = self.page.as_ref().zip(self.doc.as_ref())?;
            let piece = page.diagram_here(doc.text())?;
            let code = code_of(doc.text(), &page.split.pieces, piece);
            if emptiness(&code).is_some() {
                return Some(true);
            }
            let seen = self.diagrams.seen(self.diagram_owner(), &code)?;
            Some(seen.failure.is_none() && seen.picture.places.is_some())
        };
        takes() == Some(true)
    }

    /// Shows the part that is selected after an action, and tells of it with `text`. Without that it was not made.
    fn tell_made(&mut self, text: Option<String>, tx: &mut Tx) {
        let Some(text) = text else {
            self.tell_diagram_note(tx);
            return;
        };
        self.reveal_page_caret(tx);
        if let Some(page) = &mut self.page {
            page.part.is_awaited = true;
        }
        self.reveal_part(tx);
        tx.announce(text, LiveRegion::Polite);
    }

    /// Scrolls to the part that a key selected, once the drawing of the code of now is there. The caret of the page is only
    /// as high up as the part, and a wide diagram scrolls sideways.
    pub(crate) fn reveal_part(&mut self, tx: &mut Tx) {
        if !self.page.as_ref().is_some_and(|page| page.part.is_awaited) {
            return;
        }
        if self.hold_part(tx) {
            // The part has its new place only in the next frame, and a poll can still come in this one. What is read within a
            // read waits for that frame.
            tx.read_layout("doc", |_: &mut Self, _, tx| {
                tx.read_layout("doc", |s: &mut Self, _, tx| s.reveal_part(tx));
                tx.wake_after(Duration::ZERO);
            });
            return;
        }
        let (Some(page), Some(doc)) = (&mut self.page, &self.doc) else {
            return;
        };
        let own = page.own_part().zip(page.part_code(doc.text()));
        let Some((PartPlace { part, .. }, (id, code))) = own else {
            page.part.is_awaited = false;
            return;
        };
        let picture = self.diagrams.picture(&code);
        let is_awaited = picture.is_none() && !self.diagrams.has_failed(&code);
        page.part.is_awaited = is_awaited;
        let places = picture.as_ref().and_then(|picture| picture.places.as_ref());
        let is_seen = places.is_some_and(|places| top_of(places, part).is_some());
        let row = self.page_row_key(id);
        tx.read_layout(row.clone(), move |_: &mut Self, place, tx| {
            // Far out of view, the row is not built. The part has no place before it is, and only a row that is built asks for
            // its drawing. If that does not show the part, or is not made, the row is all there is to see.
            if place.is_none() || !is_seen && !is_awaited {
                tx.scroll_into_view(row);
            }
            if is_seen {
                tx.scroll_into_view(part_key(id, part));
            }
        });
    }

    /// The drawing in which the selected part is seen. `None` if it is not: nobody would see what an edit changes. So it is
    /// after an edit that cannot be drawn, and after an undo or redo whose drawing is not there yet.
    pub(in crate::page) fn seen_part(&self) -> Option<Seen> {
        let (page, doc) = self.page.as_ref().zip(self.doc.as_ref())?;
        let (_, code) = page.part_code(doc.text())?;
        let seen = self.diagrams.seen(self.diagram_owner(), &code)?;
        let part = part_in(&seen, page.own_part()?.part, &code)?;
        let is_there = top_of(seen.picture.places.as_ref()?, part).is_some();
        (is_there && seen.failure.is_none()).then_some(seen)
    }
}

impl Page {
    /// Scrolls to the selected part once its drawing is there. Returns whether there is one.
    pub(crate) fn await_part(&mut self) -> bool {
        self.part.is_awaited = self.own_part().is_some();
        self.part.is_awaited
    }

    /// Does not scroll to the part that a key selected any more.
    pub(crate) fn forget_awaited_part(&mut self) {
        self.part.is_awaited = false;
    }

    /// The id and the code of the diagram with the selected part.
    pub(super) fn part_code(&self, text: &str) -> Option<(BlockId, String)> {
        let piece = self.own_part()?.piece;
        Some((self.ids[piece], code_of(text, &self.split.pieces, piece)))
    }

    fn delete_own_part(&mut self, doc: &mut Document, seen: &Seen) -> Result<Deleted, Refused> {
        let PartPlace { part, .. } = self.own_part().ok_or(Refused::Unwritable)?;
        let mut deleted = None;
        self.act(
            doc,
            &Action::Delete(part),
            |code, Changed { chart: after, .. }| {
                deleted = Deleted::of(code, &read(code, &LIMITS).ok()?, part);
                let places = seen.picture.places.as_ref()?;
                let from = middle_of(places, part_in(seen, part, code)?)?;
                let next = nearest(places, from, None, |name| number_of(after, name).is_some())?;
                number_of(after, next).map(ChartPart::Box)
            },
        )?;
        deleted.ok_or(Refused::Unwritable)
    }

    /// Makes `action` in the diagram with the caret. `next` gets the code and what the action
    /// changes, and says what is selected then. Without that, the caret goes on the diagram. `Err` changes nothing.
    pub(super) fn act(
        &mut self,
        doc: &mut Document,
        action: &Action,
        next: impl FnOnce(&str, &Changed) -> Option<ChartPart>,
    ) -> Result<(), Refused> {
        let piece = self.diagram_here(doc.text());
        let piece = piece.ok_or(Refused::Unwritable)?;
        let at = Spot {
            text: doc.text(),
            ending: doc.ending(),
            split: &self.split,
            piece,
        };
        let block = Fenced::new(at).ok_or(Refused::Unwritable)?;
        let code = block.code();
        let changed = match read(code, &LIMITS) {
            Ok(chart) => change(code, &chart, action, &LIMITS)?,
            Err(Unread::Empty) if *action == Action::NewAlone => first_box(code, &LIMITS)?,
            Err(_) => return Err(Refused::Unwritable),
        };
        if changed.changes.is_empty() {
            return Ok(());
        }
        let after = &changed.chart;
        let items = after.boxes().len() + after.arrows().len() + after.subgraphs().len();
        if !allows(&changed.code, items) {
            return Err(Refused::TooLarge);
        }
        let next = next(code, &changed);
        let caret = next.map_or(0, |part| changed.chart.place(part).start);
        let edited = block.write(&changed.changes, caret);
        let edited = edited.ok_or(Refused::Unwritable)?;
        let made = doc.replace_at(edited.made, edited.caret);
        let (made, caret) = made.ok_or(Refused::Unwritable)?;
        let is_awaited = self.part.is_awaited;
        self.update(doc.text(), &made, caret);
        // The diagram is the piece that it was, since its fences and all around it stay.
        if let Some(part) = next.filter(|_| self.active.place == Where::On(piece)) {
            self.go_to(doc.text(), Where::Part(PartPlace { piece, part }), caret);
            // What is typed into a new box can come before its drawing.
            self.part.is_awaited = is_awaited;
        }
        Ok(())
    }
}

pub(super) fn number_of(chart: &Chart, name: &str) -> Option<u32> {
    let mut boxes = (0..).zip(chart.boxes());
    boxes.find_map(|(number, own)| (own.name == name).then_some(number))
}

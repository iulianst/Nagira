//! Types the text of a box or an arrow. The field with the caret has that text. It is clear while the box is only selected,
//! and what is typed goes to its end. Once the text is open, the field shows it in the place of the picture's. What is typed
//! takes the place only of what is drawn as marked: that is also all of the text of a new box.

use nagira_core::history::StepKind;
use nagira_core::newline::{LineEnding, normalize};
use nagira_markdown::edit::{Fenced, Spot};
use nagira_markdown::flowchart::{Action, ChartPart, Refused, read};
use rune::{Ime, Tx};

use super::note::Refusal;
use super::{PartPlace, PartText};
use crate::State;
use crate::diagrams::LIMITS;
use crate::document::Document;
use crate::page::draw::Target;
use crate::page::{Active, Page, Where};

/// What the field of an open text shows, and what is selected in it.
#[derive(Clone, Debug)]
pub(in crate::page) struct Shown {
    pub(super) text: String,
    anchor: usize,
    caret: usize,
}

impl Shown {
    pub(super) fn at_end(text: String) -> Self {
        let end = text.len();
        Self {
            text,
            anchor: end,
            caret: end,
        }
    }

    pub(super) fn is_all_selected(&self) -> bool {
        self.anchor.abs_diff(self.caret) == self.text.len()
    }
}

impl State {
    /// A click at this point of the window was on the part that was selected already. It opens its text, with the caret at
    /// the nearest letter.
    pub(in crate::page) fn open_text_at(&mut self, [x, y]: [f32; 2], tx: &mut Tx) {
        let Some(target) = self.page.as_ref().and_then(Page::text_target) else {
            return;
        };
        if self.seen_part().is_none() && !self.is_text_open() {
            return;
        }
        tx.text_offset_at(target.key(), x, y, move |s: &mut Self, at, _| {
            s.on_page(|page, doc| {
                // Something else can have happened since.
                if page.text_target() == Some(target) {
                    page.open_text(doc, at);
                }
            });
        });
    }

    /// Opens the text of the selected part for a key, with the caret at its end.
    pub(super) fn open_text(&mut self) {
        if self.seen_part().is_some() {
            self.on_page(|page, doc| page.open_text(doc, None));
        }
    }

    /// The step `kind` was made in the field at the time `now`. In the text of a part, a letter has a very large drawing
    /// wait.
    pub(in crate::page) fn note_letter(&mut self, kind: StepKind, now: f64) {
        let is_letter = matches!(kind, StepKind::Typing | StepKind::Deletion);
        let own = self.page.as_ref().zip(self.doc.as_ref());
        let own = own.filter(|(page, _)| is_letter && page.is_text_open());
        if let Some((_, code)) = own.and_then(|(page, doc)| page.part_code(doc.text())) {
            self.diagrams.typed(code, now);
        }
    }

    pub(super) fn is_text_open(&self) -> bool {
        self.page.as_ref().is_some_and(Page::is_text_open)
    }
}

impl Page {
    /// Whether the text of the selected part is open.
    pub(in crate::page) fn is_text_open(&self) -> bool {
        self.part.text == PartText::Open
    }

    /// Whether the field of the selected part shows its text: it is open, or that of a new box.
    pub(in crate::page) fn is_text_shown(&self) -> bool {
        self.part.text != PartText::Closed
    }

    /// Marks the text of the new box that is selected.
    pub(super) fn mark_new(&mut self) {
        if self.own_part().is_some() {
            self.part.text = PartText::New;
            self.rest_text();
        }
    }

    /// Selects in a text that is not open what a letter takes the place of: all of it in a new box, else nothing at its end.
    pub(super) fn rest_text(&mut self) {
        let end = self.active.field.text.len();
        let is_marked = self.part.text == PartText::New;
        let start = if is_marked { 0 } else { end };
        self.active.select(start, end);
    }

    /// The field of the selected part.
    fn text_target(&self) -> Option<Target> {
        self.own_part().map(|_| self.active_target())
    }

    /// What the field of the selected part shows, with the text being composed.
    pub(in crate::page) fn shown_text(&self) -> String {
        self.active.edit.display().0
    }

    /// The text of a part as it shows. `None` if it takes none.
    pub(in crate::page) fn text_of_part(&self, text: &str, own: PartPlace) -> Option<String> {
        let PartPlace { piece, part } = own;
        let at = Spot {
            text,
            ending: LineEnding::Lf,
            split: &self.split,
            piece,
        };
        let chart = read(Fenced::new(at)?.code(), &LIMITS).ok()?;
        if !chart.takes_text(part) {
            return None;
        }
        match part {
            ChartPart::Box(number) => Some(chart.boxes().get(number as usize)?.text.clone()),
            ChartPart::Arrow(number) => {
                let text = &chart.arrows().get(number as usize)?.text;
                Some(text.clone().unwrap_or_default())
            }
        }
    }

    /// Opens the text of the selected part, with the caret at `at` or at its end. Nothing happens if it takes none.
    pub(in crate::page) fn open_text(&mut self, doc: &mut Document, at: Option<usize>) {
        let own = self.own_part();
        if own.is_none_or(|own| self.text_of_part(doc.text(), own).is_none()) {
            return;
        }
        doc.end_run();
        self.part.text = PartText::Open;
        let at = at.unwrap_or(self.active.field.text.len());
        self.active.select(at, at);
    }

    /// Closes the open text. The part stays selected. What waits at the ends of the text goes. Returns whether one was open.
    pub(super) fn close_text(&mut self, doc: &mut Document) -> bool {
        let Some(own) = self.own_part().filter(|_| self.is_text_open()) else {
            return false;
        };
        doc.end_run();
        let is_awaited = self.part.is_awaited;
        self.go_to(doc.text(), Where::Part(own), self.active.caret);
        self.part.is_awaited = is_awaited;
        true
    }

    /// Selects all of the open text.
    pub(in crate::page) fn select_text(&mut self) {
        self.active.select(0, self.active.field.text.len());
    }

    /// Text is being composed in the field of the selected part, which opens it. What was marked still is, and stays if the
    /// composition is cancelled.
    pub(in crate::page) fn compose_text(&mut self, text: &str, own: PartPlace) {
        if self.text_of_part(text, own).is_some() {
            self.part.text = PartText::Open;
        } else {
            let none = Ime::Preedit(String::new(), None, Vec::new());
            self.active.edit.ime(&none);
        }
    }

    /// Takes what was edited in the field of the selected part into its chart. Blanks around the text wait in the field until
    /// more is typed, since a chart does not show them.
    pub(in crate::page) fn take_text(
        &mut self,
        doc: &mut Document,
        own: PartPlace,
        kind: StepKind,
    ) {
        let edit = &self.active.edit;
        if edit.is_composing() || edit.text == self.active.field.text {
            return;
        }
        let new = Shown {
            text: normalize(&edit.text, LineEnding::Lf),
            anchor: edit.anchor,
            caret: edit.focus,
        };
        self.part.refused = None;
        let old = self.text_of_part(doc.text(), own);
        // Only what is typed or set goes into a text that is not open. A key that deletes takes the whole part.
        let is_new = matches!(kind, StepKind::Typing | StepKind::Paste | StepKind::Cut);
        let old = old.filter(|_| self.is_text_open() || is_new);
        let Some(old) = old else {
            self.show_last_text();
            return;
        };
        if new.text.len() > LIMITS.bytes {
            // Also blanks that would wait: the field would take long to show them.
            self.refuse_text(Refused::TooLarge);
            return;
        }
        let made = if only_adds_blanks(&old, &new.text) {
            Ok(())
        } else {
            let action = Action::Text(own.part, new.text.clone());
            self.act(doc, &action, |_, changed| changed.part)
        };
        // Else the caret is on the diagram.
        let is_there = self.own_part() == Some(own);
        match made {
            Ok(()) if is_there => self.show_text(&new),
            Ok(()) => {}
            Err(refused) => self.refuse_text(refused),
        }
    }

    pub(super) fn refuse_text(&mut self, refused: Refused) {
        self.show_last_text();
        self.part.refused = Some(Refusal::Text(refused));
    }

    /// Shows in the field what it had before an edit that is not made.
    fn show_last_text(&mut self) {
        let last = self.last_shown();
        let before = self.part.text;
        self.show_text(&last);
        self.part.text = before;
        if before != PartText::Open {
            self.rest_text();
        }
    }

    /// What the field had before an edit in it that is not taken yet.
    fn last_shown(&self) -> Shown {
        let active = &self.active;
        let (anchor, caret) = if active.is_backward {
            (active.placed, active.from)
        } else {
            (active.from, active.placed)
        };
        Shown {
            text: active.field.text.clone(),
            anchor,
            caret,
        }
    }

    /// The same if the text is open, for [`Page::show_text`].
    pub(in crate::page) fn open_shown(&self) -> Option<Shown> {
        self.is_text_open().then(|| self.last_shown())
    }

    /// Shows this text, open, in the field of the selected part.
    pub(in crate::page) fn show_text(&mut self, shown: &Shown) {
        self.part.text = PartText::Open;
        self.active.field.text.clone_from(&shown.text);
        self.active.edit.replace_text(shown.text.as_str());
        self.active.select(shown.anchor, shown.caret);
    }

    /// Follows the caret that Rune moved in the field of the selected part. Returns whether it moved.
    pub(in crate::page) fn follow_text(&mut self) -> bool {
        let Active {
            edit,
            field,
            from,
            placed,
            is_backward,
            ..
        } = &self.active;
        if edit.text != field.text || edit.is_composing() {
            return false;
        }
        // Rune tells of no edit if what is typed over a marked text is the same. Only the caret is behind it then, and more
        // can follow.
        let end = field.text.len();
        if self.part.text == PartText::New && end > 0 && edit.range() == (end, end) {
            self.part.text = PartText::Open;
        }
        if !self.is_text_open() {
            self.rest_text();
            return false;
        }
        let has_moved =
            (*from, *placed) != edit.range() || *is_backward != (edit.anchor > edit.focus);
        let (anchor, caret) = (edit.anchor, edit.focus);
        self.active.select(anchor, caret);
        has_moved
    }

    /// Takes away the blanks that wait in the open text. Returns whether there were some.
    pub(crate) fn drop_blanks(&mut self, text: &str) -> bool {
        let Some(last) = self.waited_on(text) else {
            return false;
        };
        self.show_text(&Shown::at_end(last));
        true
    }

    /// Whether blanks wait in the open text.
    pub(crate) fn has_blanks(&self, text: &str) -> bool {
        self.waited_on(text).is_some()
    }

    /// The text of the part in the document, if the open field has another one. Blanks alone don't wait: nobody sees them.
    fn waited_on(&self, text: &str) -> Option<String> {
        let own = self.own_part().filter(|_| self.is_text_open())?;
        let last = self.text_of_part(text, own)?;
        let shown = &self.active.field.text;
        (last != *shown && !shown.trim().is_empty()).then_some(last)
    }
}

/// Whether `new` is `old` with only blanks added around it.
fn only_adds_blanks(old: &str, new: &str) -> bool {
    let is_blank = |text: &str| text.trim().is_empty();
    if old.is_empty() {
        return is_blank(new);
    }
    new.split_once(old)
        .is_some_and(|(before, after)| is_blank(before) && is_blank(after))
}

/// Whether a field with `shown` has the text `own` of the document, but for blanks around it and around its lines.
pub(super) fn shows_same(own: &str, shown: &str) -> bool {
    let shown_lines = shown.trim().lines();
    only_adds_blanks(own, shown)
        || own.lines().count() == shown_lines.clone().count()
            && own
                .lines()
                .zip(shown_lines)
                .all(|(own, shown)| only_adds_blanks(own, shown))
}

//! The document's undo history. Every edit, in either mode, is recorded by comparing the text with what
//! it was when last recorded, so none counts twice and what an edit changed by itself is part of it.

use std::time::Instant;

use nagira_core::history::{Change, History, Step, StepKind};
use nagira_core::{ByteRange, Replacement};

use super::Document;

/// Which way to go in the history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Way {
    /// To the text before the last edit.
    Undo,
    /// To the text after the edit undone last.
    Redo,
}

/// Where the caret was before or after an edit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stop {
    /// The selection: where it was started, and the caret.
    pub selection: (usize, usize),
}

/// The history, and what the text was when it last got a step.
#[derive(Clone, Debug)]
pub(super) struct Past {
    history: History<Stop>,
    text: String,
    /// The editor's revision of that text.
    revision: u64,
    /// The selection in the source editor, as last seen with that text.
    seen: (usize, usize),
    /// The selection the last recorded edit left.
    left: (usize, usize),
}

impl Past {
    pub fn new(text: &str, revision: u64) -> Self {
        Self {
            history: History::default(),
            text: text.to_owned(),
            revision,
            seen: (0, 0),
            left: (0, 0),
        }
    }
}

impl Document {
    /// Puts the caret at `caret` in the source editor.
    pub fn set_caret(&mut self, caret: usize) {
        self.edit.set_caret(caret);
        self.see_selection();
    }

    /// Notes the selection in the source editor, for the next edit. One that an edit just made is noted
    /// when that is recorded.
    pub fn see_selection(&mut self) {
        if self.edit.content_revision() == self.past.revision {
            self.past.seen = (self.edit.anchor, self.edit.focus);
            if self.past.seen != self.past.left {
                self.end_run();
            }
        }
    }

    /// The text before the edit that is not recorded yet.
    pub(super) fn earlier(&self) -> &str {
        &self.past.text
    }

    /// Records what was edited in the source editor since the last time, as one step. Nothing, if the
    /// text is the same.
    pub fn record(&mut self, kind: StepKind) {
        let before = Stop {
            selection: self.past.seen,
        };
        let after = Stop {
            selection: (self.edit.anchor, self.edit.focus),
        };
        self.record_between(kind, before, after);
    }

    /// As [`Document::record`], with where the caret was before the edit and is after it.
    pub(crate) fn record_between(&mut self, kind: StepKind, before: Stop, after: Stop) {
        let start = |stop: &Stop| stop.selection.0.min(stop.selection.1);
        let hint = start(&before).min(start(&after));
        let change = if self.edit.content_revision() == self.past.revision {
            None
        } else {
            Change::between(&self.past.text, &self.edit.text, hint)
        };
        if let Some(change) = change {
            change.apply(&mut self.past.text);
            self.add(kind, vec![change], before, after);
        } else {
            self.settle();
        }
    }

    /// Records an edit in several places, if `changes` are what was edited.
    pub(super) fn record_changes(&mut self, kind: StepKind, changes: Vec<Change>, before: Stop) {
        let mut text = self.past.text.clone();
        let fits = changes.iter().all(|change| change.apply(&mut text)) && text == self.edit.text;
        if !fits || text == self.past.text {
            self.record(kind);
            return;
        }
        self.past.text = text;
        let after = Stop {
            selection: (self.edit.anchor, self.edit.focus),
        };
        self.add(kind, changes, before, after);
    }

    fn add(&mut self, kind: StepKind, changes: Vec<Change>, before: Stop, after: Stop) {
        let goes_on = before.selection == self.past.left;
        self.past.left = after.selection;
        let step = Step::new(kind, changes, before, after);
        self.past.history.record(step, goes_on, Instant::now());
        self.settle();
    }

    /// Takes the editor's text as the recorded one. Its own history has nothing more to do.
    fn settle(&mut self) {
        self.edit.clear_history();
        self.past.revision = self.edit.content_revision();
        self.see_selection();
    }

    /// Makes the next edit a step of its own.
    pub fn end_run(&mut self) {
        self.past.history.end_run();
    }

    /// Goes up to `steps` steps in the history. Returns what changed in the text and where the caret
    /// goes, or `None` without a step.
    pub(crate) fn travel(&mut self, way: Way, steps: usize) -> Option<(Replacement, Stop)> {
        self.record(StepKind::Other);
        let Past { history, text, .. } = &mut self.past;
        let before = text.clone();
        let go = |_| match way {
            Way::Undo => history.undo(text),
            Way::Redo => history.redo(text),
        };
        let stop = (0..steps).map_while(go).last()?;
        let (anchor, caret) = stop.selection;
        let made = Change::between(&before, text, anchor.min(caret)).map_or_else(
            Replacement::default,
            |change| Replacement {
                range: ByteRange::new(change.at as u32, (change.at + change.old.len()) as u32),
                text: change.new,
            },
        );
        self.edit.amend_text(text.clone());
        self.edit.set_selection(anchor, caret);
        self.settle();
        Some((made, stop))
    }
}

#[cfg(test)]
mod tests;

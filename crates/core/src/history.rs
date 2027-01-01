//! The undo history of one document: the steps that led to its text, and the undone ones.
//!
//! A step holds the exact bytes that went and that came, so undoing all of them gives the original
//! bytes. It also holds what the caret was in, which only the caller looks into.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How many steps a history holds at most.
const MAX_STEPS: usize = 1_000;
/// How many bytes of text its steps hold at most.
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// How long typing can pause and still be one step.
const PAUSE: Duration = Duration::from_secs(2);

/// Bytes of a text and what took their place. Unlike a [`Replacement`](crate::Replacement) it is
/// already made, and it can start or end between a `\r` and a `\n`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Change {
    /// Where the change starts.
    pub at: usize,
    /// The text that went.
    pub old: String,
    /// The text that came.
    pub new: String,
}

impl Change {
    /// What leads from `old` to `new`, if they differ. Where several places give the same text, as for
    /// a letter among equal ones, it is the one nearest to `hint`.
    #[must_use]
    pub fn between(old: &str, new: &str, hint: usize) -> Option<Self> {
        if old == new {
            return None;
        }
        let shorter = old.len().min(new.len());
        let mut start = common_start(old.as_bytes(), new.as_bytes());
        let mut rest = common_end(old.as_bytes(), new.as_bytes());
        if start + rest > shorter {
            let hint = old.floor_char_boundary(hint);
            start = hint.clamp(shorter - rest, start);
            rest = shorter - start;
        }
        while !old.is_char_boundary(start) {
            start -= 1;
        }
        while !old.is_char_boundary(old.len() - rest) {
            rest -= 1;
        }
        Some(Self {
            at: start,
            old: old[start..old.len() - rest].to_owned(),
            new: new[start..new.len() - rest].to_owned(),
        })
    }

    /// Makes the change in `text`. Returns whether it held what goes.
    pub fn apply(&self, text: &mut String) -> bool {
        swap(text, self.at, &self.old, &self.new)
    }

    /// Takes the change back in `text`. Returns whether it held what came.
    pub fn revert(&self, text: &mut String) -> bool {
        swap(text, self.at, &self.new, &self.old)
    }

    /// Takes in `next`, a change made after this one, if the two touch.
    fn join(&mut self, next: &Self) -> bool {
        let (start, end) = (self.at, self.at + self.new.len());
        let (from, to) = (next.at, next.at + next.old.len());
        if to < start || end < from {
            return false;
        }
        if to > end {
            self.old.push_str(&next.old[end - from..]);
        }
        if from < start {
            self.old.insert_str(0, &next.old[..start - from]);
            self.at = from;
        }
        let kept = from.saturating_sub(start)..to.min(end) - start;
        self.new.replace_range(kept, &next.new);
        true
    }

    fn len(&self) -> usize {
        self.old.len() + self.new.len()
    }
}

/// Puts `new` in place of `old` at `at`, if `text` holds it there.
fn swap(text: &mut String, at: usize, old: &str, new: &str) -> bool {
    let range = at..at + old.len();
    let holds = text.get(range.clone()) == Some(old);
    if holds {
        text.replace_range(range, new);
    }
    holds
}

/// Makes `changes` with `make`. If one does not fit, `text` stays as it was.
fn all_or_none<'a>(
    text: &mut String,
    mut changes: impl ExactSizeIterator<Item = &'a Change>,
    make: impl Fn(&Change, &mut String) -> bool,
) -> bool {
    let before = (changes.len() > 1).then(|| text.clone());
    let fits = changes.all(|change| make(change, text));
    if let Some(before) = before.filter(|_| !fits) {
        *text = before;
    }
    fits
}

/// How many bytes at a time are compared.
const BLOCK: usize = 1024;

/// How many bytes `a` and `b` have in common at their start.
fn common_start(a: &[u8], b: &[u8]) -> usize {
    let blocks = a.as_chunks::<BLOCK>().0.iter().zip(b.as_chunks().0);
    let same = blocks.take_while(|(a, b)| a == b).count() * BLOCK;
    let rest = a[same..].iter().zip(&b[same..]);
    same + rest.take_while(|(a, b)| a == b).count()
}

/// How many bytes `a` and `b` have in common at their end.
fn common_end(a: &[u8], b: &[u8]) -> usize {
    let (a_blocks, b_blocks) = (a.as_rchunks::<BLOCK>().1, b.as_rchunks().1);
    let blocks = a_blocks.iter().rev().zip(b_blocks.iter().rev());
    let same = blocks.take_while(|(a, b)| a == b).count() * BLOCK;
    let (a, b) = (&a[..a.len() - same], &b[..b.len() - same]);
    let rest = a.iter().rev().zip(b.iter().rev());
    same + rest.take_while(|(a, b)| a == b).count()
}

/// What a step did, to name it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepKind {
    /// Text was typed or composed.
    Typing,
    /// Text was deleted.
    Deletion,
    /// Enter: a new line, item or paragraph.
    LineBreak,
    /// Text was pasted.
    Paste,
    /// Text was cut.
    Cut,
    /// An item went a level in or out.
    Indent,
    /// The box of a task was checked or cleared.
    TaskBox,
    /// Text was dragged to its place.
    Move,
    /// Text became bold, or stopped being so.
    Bold,
    /// The same for italic.
    Italic,
    /// The same for struck text.
    Strikethrough,
    /// The same for inline code.
    InlineCode,
    /// A link was made, changed or taken off.
    Link,
    /// Blocks became paragraphs.
    Paragraph,
    /// Blocks became headings, or headings of another level.
    Heading,
    /// Blocks became items with a bullet, or stopped being so.
    BulletedList,
    /// The same for a number.
    NumberedList,
    /// The same for a box.
    TaskList,
    /// Blocks went into a quote, or out of one.
    Quote,
    /// Blocks became code, or code became text.
    CodeBlock,
    /// The items of a list got other numbers.
    Numbering,
    /// A table was put in.
    InsertTable,
    /// A row of a table came or went.
    TableRow,
    /// The same for a column.
    TableColumn,
    /// A table was deleted.
    DeleteTable,
    /// The diagram with the caret was deleted.
    DeleteDiagram,
    /// A box of a flowchart was made, with an arrow to it if it was made from another one.
    NewBox,
    /// A box of a flowchart was deleted, with its arrows.
    DeleteBox,
    /// An arrow of a flowchart was deleted.
    DeleteArrow,
    /// Any other edit, such as one of an assistive tool.
    Other,
}

impl StepKind {
    /// Whether edits of this kind that follow each other are one step.
    const fn runs(self) -> bool {
        matches!(self, Self::Typing | Self::Deletion)
    }
}

/// One step of the history. `P` is what the caret was in.
#[derive(Clone, Debug)]
pub struct Step<P> {
    kind: StepKind,
    changes: Vec<Change>,
    before: P,
    after: P,
}

impl<P> Step<P> {
    /// A step that made `changes`, each in the text that those before it left.
    pub const fn new(kind: StepKind, changes: Vec<Change>, before: P, after: P) -> Self {
        Self {
            kind,
            changes,
            before,
            after,
        }
    }

    fn len(&self) -> usize {
        self.changes.iter().map(Change::len).sum()
    }

    /// Takes in `next`, the step after this one.
    fn join(&mut self, next: Self) {
        for change in next.changes {
            if !self
                .changes
                .last_mut()
                .is_some_and(|last| last.join(&change))
            {
                self.changes.push(change);
            }
        }
        self.after = next.after;
    }
}

/// The steps of a document that can be undone and redone.
#[derive(Clone, Debug)]
pub struct History<P> {
    undo: VecDeque<Step<P>>,
    /// The undone steps, the one undone last at the end.
    redo: Vec<Step<P>>,
    /// How many bytes of text the steps hold.
    bytes: usize,
    /// When the last edit was made, while others can still join its step.
    run: Option<Instant>,
}

impl<P> Default for History<P> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            bytes: 0,
            run: None,
        }
    }
}

impl<P: Clone> History<P> {
    /// Adds a step that was just made, and drops the undone ones. `goes_on` says that the caret was
    /// where the step before left it: then typing goes on with that step.
    pub fn record(&mut self, step: Step<P>, goes_on: bool, now: Instant) {
        self.bytes -= self.redo.drain(..).map(|step| step.len()).sum::<usize>();
        let is_run = goes_on
            && step.kind.runs()
            && self
                .run
                .is_some_and(|last| now.saturating_duration_since(last) <= PAUSE);
        match self.undo.back_mut() {
            Some(last) if is_run && last.kind == step.kind => {
                self.bytes -= last.len();
                last.join(step);
                self.bytes += last.len();
            }
            _ => {
                self.bytes += step.len();
                self.undo.push_back(step);
            }
        }
        self.run = Some(now);
        while self.undo.len() > 1 && (self.undo.len() > MAX_STEPS || self.bytes > MAX_BYTES) {
            self.bytes -= self.undo.pop_front().map_or(0, |step| step.len());
        }
    }

    /// Makes the next edit a step of its own.
    pub const fn end_run(&mut self) {
        self.run = None;
    }

    /// Takes the last step back in `text`. Returns what the caret was in before it.
    pub fn undo(&mut self, text: &mut String) -> Option<P> {
        self.end_run();
        let step = self.undo.pop_back()?;
        let is_undone = all_or_none(text, step.changes.iter().rev(), Change::revert);
        if !is_undone {
            self.clear();
            return None;
        }
        let before = step.before.clone();
        self.redo.push(step);
        Some(before)
    }

    /// Makes the step undone last again in `text`. Returns what the caret was in after it.
    pub fn redo(&mut self, text: &mut String) -> Option<P> {
        self.end_run();
        let step = self.redo.pop()?;
        let is_redone = all_or_none(text, step.changes.iter(), Change::apply);
        if !is_redone {
            self.clear();
            return None;
        }
        let after = step.after.clone();
        self.undo.push_back(step);
        Some(after)
    }

    /// Forgets all steps: they do not lead to the text.
    fn clear(&mut self) {
        *self = Self::default();
    }

    /// How many bytes of text the steps hold.
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }

    /// The kinds of the steps that can be undone, the last one first.
    pub fn undo_kinds(&self) -> impl Iterator<Item = StepKind> {
        self.undo.iter().rev().map(|step| step.kind)
    }

    /// The kinds of the steps that can be redone, the next one first.
    pub fn redo_kinds(&self) -> impl Iterator<Item = StepKind> {
        self.redo.iter().rev().map(|step| step.kind)
    }
}

#[cfg(test)]
mod tests;

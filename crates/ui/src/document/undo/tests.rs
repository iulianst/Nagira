use super::*;
use StepKind::{Deletion, LineBreak, Move, Other, Paste, Typing};

impl Document {
    /// The kinds of the steps that way, the nearest first.
    pub(crate) fn steps(&self, way: Way) -> Vec<StepKind> {
        match way {
            Way::Undo => self.past.history.undo_kinds().collect(),
            Way::Redo => self.past.history.redo_kinds().collect(),
        }
    }

    /// Undoes one step.
    pub(crate) fn undo(&mut self) {
        self.travel(Way::Undo, 1);
    }

    /// Redoes one step.
    pub(crate) fn redo(&mut self) {
        self.travel(Way::Redo, 1);
    }
}

fn with_caret(text: &str, caret: usize) -> Document {
    let mut doc = Document::from_text(text, false);
    doc.set_caret(caret);
    doc
}

/// Types as the source editor does.
fn types(doc: &mut Document, text: &str) {
    for letter in text.chars() {
        doc.edit.insert(&letter.to_string());
        doc.record(Typing);
    }
}

#[test]
fn a_run_of_typing_is_one_step_and_brings_the_caret_back() {
    let mut doc = with_caret("ab", 1);
    types(&mut doc, "xyz");
    assert_eq!(doc.steps(Way::Undo), [Typing]);
    doc.undo();
    assert_eq!((doc.text(), doc.edit.range()), ("ab", (1, 1)));
    assert_eq!(doc.steps(Way::Redo), [Typing]);
    doc.redo();
    assert_eq!((doc.text(), doc.edit.range()), ("axyzb", (4, 4)));
}

#[test]
fn a_caret_that_went_elsewhere_starts_a_new_step() {
    let mut doc = with_caret("ab", 1);
    types(&mut doc, "x");
    doc.set_caret(0);
    types(&mut doc, "y");
    assert_eq!(doc.steps(Way::Undo), [Typing, Typing]);
}

#[test]
fn a_save_starts_a_new_step_and_keeps_the_others() {
    let mut doc = with_caret("a\r\nb", 1);
    types(&mut doc, "x");
    let write = doc.start_save();
    doc.saved(write.text);
    types(&mut doc, "y");
    assert_eq!(doc.steps(Way::Undo), [Typing, Typing]);
    doc.undo();
    assert!(!doc.is_dirty());
    doc.undo();
    assert_eq!(doc.text(), "a\r\nb");
    assert!(doc.is_dirty());
}

#[test]
fn the_selection_comes_back() {
    let mut doc = Document::from_text("one two", false);
    doc.edit.set_selection(7, 4);
    doc.see_selection();
    types(&mut doc, "2");
    doc.undo();
    assert_eq!((doc.edit.anchor, doc.edit.focus), (7, 4));
    assert_eq!(doc.text(), "one two");
}

#[test]
fn what_keeps_two_line_breaks_apart_goes_with_its_step() {
    let mut doc = Document::from_text("x\rZ\ny", false);
    let range = ByteRange::new(2, 3);
    let text = String::new();
    doc.replace(Replacement { range, text });
    doc.record(Deletion);
    assert_eq!(doc.text(), "x\r\n\ny");
    doc.undo();
    assert_eq!(doc.text(), "x\rZ\ny");
    doc.redo();
    assert_eq!(doc.text(), "x\r\n\ny");
}

#[test]
fn a_moved_text_is_one_step_that_holds_only_that_text() {
    let far = "-".repeat(1_000);
    let text = format!("a\r\n{far}\r\n");
    let mut doc = Document::from_text(&text, false);
    doc.edit.set_selection(0, 3);
    assert!(doc.edit.drag_selection_to(text.len(), false));
    doc.repair_drop();
    let moved = format!("{far}\r\na\r\n");
    assert_eq!(doc.text(), moved);
    assert_eq!(doc.steps(Way::Undo), [Move]);
    assert!(doc.past.history.bytes() < 10);
    doc.undo();
    assert_eq!((doc.text(), doc.edit.range()), (text.as_str(), (0, 3)));
    doc.redo();
    assert_eq!(doc.text(), moved);
}

#[test]
fn a_copied_text_is_a_paste() {
    let mut doc = Document::from_text("a\r\nb\r\n", false);
    doc.edit.set_selection(0, 3);
    assert!(doc.edit.drag_selection_to(6, true));
    doc.repair_drop();
    assert_eq!(doc.steps(Way::Undo), [Paste]);
}

#[test]
fn several_steps_are_one_change_of_the_text() {
    let mut doc = with_caret("one two three", 0);
    doc.paste("A");
    doc.set_caret(9);
    doc.paste("B");
    doc.set_caret(14);
    doc.insert_line_break();
    assert_eq!(doc.steps(Way::Undo), [LineBreak, Paste, Paste]);
    let edited = doc.text().to_owned();
    let (made, stop) = doc.travel(Way::Undo, 2).expect("two steps");
    assert_eq!(doc.text(), "Aone two three");
    assert_eq!(made.apply(&edited).as_deref(), Some(doc.text()));
    assert_eq!(stop.selection, (9, 9));
    assert!(doc.travel(Way::Redo, 99).is_some());
    assert_eq!(doc.text(), edited);
    assert!(doc.travel(Way::Redo, 1).is_none());
}

#[test]
fn an_edit_nobody_recorded_is_undone_too() {
    let mut doc = with_caret("a", 1);
    doc.edit.insert("b");
    doc.undo();
    assert_eq!(doc.text(), "a");
    assert_eq!(doc.steps(Way::Redo), [Other]);
}

#[test]
fn an_edit_that_changes_nothing_is_no_step() {
    let mut doc = Document::from_text("word", false);
    doc.paste("");
    doc.edit.set_selection(0, 4);
    doc.paste("word");
    assert_eq!(doc.steps(Way::Undo), []);
}

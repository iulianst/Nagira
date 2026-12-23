use super::*;
use proptest::prelude::*;

/// A text with its history. The caret stands for what a step restores.
struct Edited {
    text: String,
    caret: usize,
    history: History<usize>,
    now: Instant,
}

impl Edited {
    fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            caret: text.len(),
            history: History::default(),
            now: Instant::now(),
        }
    }

    /// Puts `new` in place of `old` bytes at `at`, and the caret after it.
    fn edit(&mut self, kind: StepKind, at: usize, old: usize, new: &str) {
        let change = Change {
            at,
            old: self.text[at..at + old].to_owned(),
            new: new.to_owned(),
        };
        assert!(change.apply(&mut self.text));
        let caret = at + new.len();
        let step = Step::new(kind, vec![change], self.caret, caret);
        self.history.record(step, true, self.now);
        self.caret = caret;
    }

    fn types(&mut self, new: &str) {
        for letter in new.chars() {
            self.edit(StepKind::Typing, self.caret, 0, &letter.to_string());
        }
    }

    fn undo(&mut self) -> Option<usize> {
        let before = self.history.undo(&mut self.text);
        self.caret = before.unwrap_or(self.caret);
        before
    }

    fn redo(&mut self) -> Option<usize> {
        self.history.redo(&mut self.text)
    }

    fn steps(&self) -> usize {
        self.history.undo_kinds().count()
    }
}

fn change(at: usize, old: &str, new: &str) -> Change {
    Change {
        at,
        old: old.to_owned(),
        new: new.to_owned(),
    }
}

#[test]
fn a_change_is_only_what_differs() {
    for (old, new, expected) in [
        ("one two", "one 2", change(4, "two", "2")),
        ("a\nb", "a\r\nb", change(1, "", "\r")),
        ("", "x", change(0, "", "x")),
        ("x", "", change(0, "x", "")),
        // `é` and `è` share their first byte, `é` and `ĩ` their last.
        ("aéb", "aèb", change(1, "é", "è")),
        ("aéb", "aĩb", change(1, "é", "ĩ")),
    ] {
        assert_eq!(Change::between(old, new, 0), Some(expected), "{old:?}");
    }
    assert_eq!(Change::between("same", "same", 0), None);
}

#[test]
fn a_change_in_a_long_text_is_found() {
    let lines: Vec<_> = (0..2_000).map(|line| format!("{line}\n")).collect();
    let text = lines.concat();
    for at in [0, 1, 1_023, 1_024, 5_000, text.len() - 1, text.len()] {
        let new = [&text[..at], "x", &text[at..]].concat();
        assert_eq!(Change::between(&text, &new, 0), Some(change(at, "", "x")));
        assert_eq!(Change::between(&new, &text, 0), Some(change(at, "x", "")));
    }
}

#[test]
fn a_change_among_equal_letters_is_at_the_hint() {
    for hint in 0..=3 {
        let put_in = Change::between("aaa", "aaaa", hint);
        assert_eq!(put_in, Some(change(hint, "", "a")));
    }
    assert_eq!(Change::between("baab", "bab", 9), Some(change(2, "a", "")));
    assert_eq!(Change::between("éé", "ééé", 1), Some(change(0, "", "é")));
}

#[test]
fn changes_that_touch_are_one() {
    for (first, next, both) in [
        (change(1, "", "x"), change(2, "", "y"), change(1, "", "xy")),
        // Backspace, then Delete.
        (change(3, "d", ""), change(2, "c", ""), change(2, "cd", "")),
        (change(1, "b", ""), change(1, "c", ""), change(1, "bc", "")),
        (
            change(2, "c", "xyz"),
            change(3, "y", "Y!"),
            change(2, "c", "xY!z"),
        ),
        (
            change(2, "c", "xy"),
            change(1, "bxyd", "-"),
            change(1, "bcd", "-"),
        ),
    ] {
        let mut text = "abcde".to_owned();
        assert!(first.apply(&mut text) && next.apply(&mut text));
        let mut joined = first.clone();
        assert!(joined.join(&next));
        assert_eq!(joined, both);
        assert!(joined.revert(&mut text));
        assert_eq!(text, "abcde");
    }
    let mut first = change(1, "", "x");
    assert!(!first.join(&change(3, "", "y")));
    assert_eq!(first, change(1, "", "x"));
}

#[test]
fn a_change_of_other_text_is_refused() {
    let mut text = "aéb".to_owned();
    assert!(!change(1, "x", "y").apply(&mut text));
    assert!(!change(2, "", "y").apply(&mut text));
    assert!(!change(9, "", "y").apply(&mut text));
    assert_eq!(text, "aéb");
}

#[test]
fn a_run_of_typing_is_one_step() {
    let mut doc = Edited::new("a");
    doc.types("bcd");
    assert_eq!(doc.steps(), 1);
    assert_eq!(doc.undo(), Some(1));
    assert_eq!(doc.text, "a");
    assert_eq!(doc.undo(), None);
    assert_eq!(doc.redo(), Some(4));
    assert_eq!(doc.text, "abcd");
    assert_eq!(doc.redo(), None);
}

#[test]
fn a_run_ends() {
    let mut doc = Edited::new("");
    doc.types("a");
    doc.history.end_run();
    doc.types("b");
    assert_eq!(doc.steps(), 2, "when it is ended");
    doc.now += Duration::from_secs(2);
    doc.types("c");
    assert_eq!(doc.steps(), 2, "not within the pause");
    doc.now += Duration::from_millis(2_001);
    doc.types("d");
    assert_eq!(doc.steps(), 3, "after a pause");
    doc.edit(StepKind::Deletion, 3, 1, "");
    doc.edit(StepKind::Deletion, 2, 1, "");
    assert_eq!(doc.steps(), 4, "when text is deleted");
    doc.types("e");
    doc.undo();
    doc.types("f");
    assert_eq!(doc.steps(), 5, "at an undo");
    doc.edit(StepKind::Paste, 0, 0, "x");
    doc.edit(StepKind::Paste, 0, 0, "x");
    assert_eq!(doc.steps(), 7, "a paste is no run");
}

#[test]
fn a_caret_that_went_elsewhere_ends_a_run() {
    let mut doc = Edited::new("ab");
    doc.types("c");
    let put_in = change(0, "", "x");
    assert!(put_in.apply(&mut doc.text));
    let step = Step::new(StepKind::Typing, vec![put_in], 0, 1);
    doc.history.record(step, false, doc.now);
    assert_eq!(doc.steps(), 2);
}

#[test]
fn a_new_edit_drops_the_undone_steps() {
    let mut doc = Edited::new("");
    doc.edit(StepKind::Paste, 0, 0, "one");
    doc.edit(StepKind::Cut, 0, 2, "");
    doc.undo();
    assert_eq!(
        doc.history.redo_kinds().collect::<Vec<_>>(),
        [StepKind::Cut]
    );
    doc.edit(StepKind::Indent, 0, 0, " ");
    assert_eq!(doc.redo(), None);
    let kinds: Vec<_> = doc.history.undo_kinds().collect();
    assert_eq!(kinds, [StepKind::Indent, StepKind::Paste]);
}

#[test]
fn the_oldest_steps_go_first() {
    let mut doc = Edited::new("");
    for _ in 0..MAX_STEPS + 5 {
        doc.edit(StepKind::Paste, 0, 0, "x");
    }
    assert_eq!(doc.steps(), MAX_STEPS);
    while doc.undo().is_some() {}
    assert_eq!(doc.text, "xxxxx");
}

#[test]
fn the_text_of_the_steps_has_a_limit() {
    let half = "x".repeat(MAX_BYTES / 2);
    let mut doc = Edited::new("");
    doc.edit(StepKind::Paste, 0, 0, "a");
    doc.edit(StepKind::Paste, 0, 0, &half);
    assert_eq!(doc.steps(), 2);
    doc.edit(StepKind::Paste, 0, 0, &half);
    assert_eq!(doc.steps(), 2);
    doc.edit(StepKind::Paste, 0, 0, &(half.clone() + &half + "x"));
    assert_eq!(doc.steps(), 1, "the last one stays");
    doc.undo();
    assert_eq!(doc.text.len(), MAX_BYTES + 1);
    doc.edit(StepKind::Paste, 0, 0, "b");
    assert_eq!(doc.steps(), 1);
}

#[test]
fn a_text_changed_behind_the_history_is_left_alone() {
    let mut doc = Edited::new("");
    doc.edit(StepKind::Paste, 0, 0, "one");
    doc.text = "two".to_owned();
    assert_eq!(doc.undo(), None);
    assert_eq!(doc.text, "two");
    assert_eq!(doc.steps(), 0);
}

#[test]
fn a_step_is_undone_whole_or_not_at_all() {
    let mut text = "ab".to_owned();
    let changes = vec![change(0, "", "x"), change(3, "", "y")];
    assert!(changes.iter().all(|change| change.apply(&mut text)));
    let mut history = History::default();
    let now = Instant::now();
    history.record(Step::new(StepKind::Move, changes, 1, 2), false, now);
    text.replace_range(0..1, "z");
    assert_eq!(history.undo(&mut text), None);
    assert_eq!(text, "zaby");
}

fn text() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec!["a", "é", "\n", "\r\n", "\r", "𝄞"]);
    prop::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat())
}

proptest! {
    #[test]
    fn a_change_leads_from_one_text_to_the_other(old in text(), new in text(), hint in 0..30_usize) {
        let mut shown = old.clone();
        if let Some(change) = Change::between(&old, &new, hint) {
            prop_assert!(change.apply(&mut shown));
            prop_assert_eq!(&shown, &new);
            prop_assert!(change.revert(&mut shown));
            prop_assert_eq!(&shown, &old);
        } else {
            prop_assert_eq!(old, new);
        }
    }

    #[test]
    fn undoing_everything_gives_the_original(
        original in text(),
        edits in prop::collection::vec((text(), any::<bool>(), 0..3_u8), 1..12),
    ) {
        let mut shown = original.clone();
        let mut history = History::default();
        let now = Instant::now();
        for (index, (next, goes_on, undone)) in edits.into_iter().enumerate() {
            if let Some(change) = Change::between(&shown, &next, 0) {
                history.record(Step::new(StepKind::Typing, vec![change], index, index + 1), goes_on, now);
                shown = next;
            }
            for _ in 0..undone {
                history.undo(&mut shown);
            }
        }
        let edited = shown.clone();
        let mut undone = 0;
        while history.undo(&mut shown).is_some() {
            undone += 1;
        }
        prop_assert_eq!(&shown, &original);
        for _ in 0..undone {
            history.redo(&mut shown);
        }
        prop_assert_eq!(shown, edited);
    }
}

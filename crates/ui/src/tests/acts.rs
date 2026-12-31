//! What a person does in the text, for random tests of both edit modes. A test mixes the strategies here by weight,
//! makes the acts one by one, looks at what it is about after each, and ends with [`undo_all`].

use std::ops::Range;

use proptest::prelude::*;
use proptest::sample::select;
use rune::{Ime, Key, KeyEvent, Mods, Runtime};

use super::helpers::{click, drag, primary, settle};
use crate::commands::Command;
use crate::document::undo::Way;
use crate::page::Page;
use crate::undo::has_focus;
use crate::{State, key};

#[derive(Clone, Debug)]
pub(crate) enum Act {
    Press(KeyEvent),
    Paste(&'static str),
    /// Text of an input method: first a draft, which is then written as another text or given up.
    Compose {
        draft: &'static str,
        written: Option<&'static str>,
    },
    /// At a point of the window, as is a drag.
    Click([f32; 2]),
    Drag([f32; 2], [f32; 2]),
    /// A command, with something filled in if it has a form.
    Run(Command),
}

/// A key without Ctrl or Cmd.
pub(crate) fn pressed(key: Key, shift: bool) -> KeyEvent {
    let mods = Mods {
        shift,
        ..Mods::default()
    };
    KeyEvent { key, mods }
}

/// One of the `keys`. `shift` says how often Shift is held.
pub(crate) fn pressing(keys: Vec<Key>, shift: f64) -> impl Strategy<Value = Act> {
    let shift = prop::bool::weighted(shift);
    (select(keys), shift).prop_map(|(key, shift)| Act::Press(pressed(key, shift)))
}

pub(crate) fn pasting(texts: Vec<&'static str>) -> impl Strategy<Value = Act> {
    select(texts).prop_map(Act::Paste)
}

pub(crate) fn composing(texts: Vec<&'static str>) -> impl Strategy<Value = Act> {
    let written = prop::option::weighted(0.7, select(texts.clone()));
    (select(texts), written).prop_map(|(draft, written)| Act::Compose { draft, written })
}

/// What moves the caret or selects: arrows, Home, End, clicks and drags. The points are in `area`, from left to right
/// and from the top to the bottom.
pub(crate) fn moving(area: [Range<f32>; 2]) -> impl Strategy<Value = Act> {
    let keys = vec![
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
    ];
    let point = move || {
        let [across, down] = area.clone();
        (across, down).prop_map(|(x, y)| [x, y])
    };
    prop_oneof![
        3 => pressing(keys, 0.25),
        2 => point().prop_map(Act::Click),
        1 => (point(), point()).prop_map(|(from, to)| Act::Drag(from, to)),
    ]
}

pub(crate) fn commands(of: Vec<Command>) -> impl Strategy<Value = Act> {
    select(of).prop_map(Act::Run)
}

/// Does what the act says, and waits until nothing moves.
pub(crate) fn make(rt: &mut Runtime<State>, act: &Act) {
    let has_composed = rt.state.page.as_ref().is_some_and(Page::has_composed);
    match act {
        Act::Press(key) => rt.key(key.clone()),
        Act::Paste(text) => rt.paste(*text),
        Act::Compose { draft, written } => {
            compose(rt, draft);
            settle(rt);
            match written {
                Some(written) => rt.ime(Ime::Commit((*written).into())),
                None => compose(rt, ""),
            }
        }
        Act::Click([x, y]) => {
            // Blocks can still slide, and a person clicks at what stands still.
            rt.frame(1.0);
            rt.pointer_move(*x, *y);
            rt.pointer_down(*x, *y);
            rt.pointer_up(*x, *y);
        }
        Act::Drag(from, to) => {
            rt.frame(1.0);
            drag(rt, (*from).into(), (*to).into());
        }
        Act::Run(command) => run(rt, *command),
    }
    settle(rt);
    if has_composed && matches!(act, Act::Click(_) | Act::Drag(..)) {
        // Known issue 144: after a draft was written or given up, a press lands some frames later, and nothing asks for
        // them. Any other press that lands late is a fault, so it gets no more frames.
        for _ in 0..2 {
            settle(rt);
        }
    }
}

fn compose(rt: &mut Runtime<State>, draft: &str) {
    // The caret is at its end. A draft that is given up has none.
    let caret = (!draft.is_empty()).then_some((draft.len(), draft.len()));
    rt.ime(Ime::Preedit(draft.into(), caret, Vec::new()));
}

fn run(rt: &mut Runtime<State>, command: Command) {
    rt.update(|s, tx| command.run(s, tx));
    settle(rt);
    for key in [Key::Text("w".to_owned()), Key::Enter, Key::Escape] {
        if rt.state.dialog.is_none() {
            return;
        }
        rt.key(pressed(key, false));
        settle(rt);
    }
}

/// Undoes or redoes once, with the button or the shortcut. A click below the text takes the keyboard from it, and the
/// shortcut goes to the window then.
pub(crate) fn go(rt: &mut Runtime<State>, way: Way, has_button: bool) {
    let (shortcut, button) = match way {
        Way::Undo => ('z', "undo"),
        Way::Redo => ('y', "redo"),
    };
    if has_button {
        click(rt, button);
        return;
    }
    let shortcut = primary(shortcut);
    let mut is_in_text = false;
    rt.update(|s, tx| {
        is_in_text = has_focus(s, tx);
        if !is_in_text {
            key(s, &shortcut, tx);
        }
    });
    if is_in_text {
        rt.key(shortcut);
    }
    settle(rt);
}

/// How many steps the history has that way.
pub(crate) fn steps(rt: &Runtime<State>, way: Way) -> usize {
    rt.state.doc.as_ref().expect("a document").steps(way).len()
}

pub(crate) fn has_open_row(rt: &Runtime<State>) -> bool {
    rt.state.page.as_ref().is_some_and(Page::has_open_row)
}

/// The text and the caret before the first step. The caret can move before that, so a test calls [`First::note`] before
/// each act.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct First {
    text: String,
    caret: usize,
}

impl First {
    pub(crate) fn of(rt: &Runtime<State>) -> Self {
        let doc = rt.state.doc.as_ref().expect("a document");
        let page = rt.state.page.as_ref();
        Self {
            text: doc.text().to_owned(),
            caret: page.map_or(doc.edit.focus, |page| page.caret() as usize),
        }
    }

    /// Takes the caret as it is now, as long as there is nothing to undo.
    pub(crate) fn note(&mut self, rt: &Runtime<State>) {
        if steps(rt, Way::Undo) == 0 && !has_open_row(rt) {
            self.caret = Self::of(rt).caret;
        }
    }
}

/// Undoes until nothing is left, and checks that the text and the caret are the `first` ones again. Each time, a row that
/// is not written yet has to close and no step may go, or without such a row, one step has to go.
pub(crate) fn undo_all(
    rt: &mut Runtime<State>,
    mut first: First,
    has_button: bool,
) -> Result<(), TestCaseError> {
    first.note(rt);
    loop {
        let (count, has_row) = (steps(rt, Way::Undo), has_open_row(rt));
        if count == 0 && !has_row {
            break;
        }
        go(rt, Way::Undo, has_button);
        let left = steps(rt, Way::Undo);
        let is_right = if has_row {
            !has_open_row(rt) && left == count
        } else {
            left + 1 == count
        };
        prop_assert!(
            is_right,
            "an undo left {} of {} steps, with an open row before: {}",
            left,
            count,
            has_row
        );
    }
    prop_assert_eq!(First::of(rt), first, "all is undone");
    Ok(())
}

mod tests {
    use nagira_core::ByteRange;
    use nagira_markdown::edit::Format;

    use super::*;
    use crate::edit_tests::{editing, editor_rect, scratch_file};
    use crate::page::tests::{field_rect, open, page, shown, text};
    use crate::tests::helpers::centre;

    /// The document in Edit mode after `acts`, with `|` at the caret.
    fn after(source: &str, acts: &[Act]) -> String {
        let mut rt = open(source);
        for act in acts {
            make(&mut rt, act);
        }
        assert!(rt.state.dialog.is_none() && !rt.state.is_composing());
        shown(&rt)
    }

    fn typed(text: &str) -> Act {
        Act::Press(pressed(Key::Text(text.to_owned()), false))
    }

    #[test]
    fn keys_pastes_and_input_methods_write() {
        let composed = |written| Act::Compose {
            draft: "か",
            written,
        };
        let all = Act::Press(primary('a'));
        assert_eq!(after("a|", &[typed("b"), typed("c")]), "abc|");
        assert_eq!(after("a|", &[Act::Paste("b\nc")]), "ab\nc|");
        assert_eq!(after("a|", &[composed(Some("カ"))]), "aカ|");
        assert_eq!(after("a|", &[composed(None)]), "a|");
        assert_eq!(after("a|b\n\nc", &[all, typed("x")]), "x|");
    }

    #[test]
    fn a_click_moves_the_caret_and_a_drag_selects() {
        let mut rt = open("|one\n\ntwo");
        let points = [0, 1].map(|piece| centre(field_rect(&rt, piece)).into());
        make(&mut rt, &Act::Click(points[1]));
        assert_eq!(shown(&rt), "one\n\ntwo|");
        make(&mut rt, &Act::Drag(points[0], points[1]));
        assert_eq!(page(&rt).ends().range(), ByteRange::new(3, 8));
        make(&mut rt, &typed("x"));
        assert_eq!(shown(&rt), "onex|");
    }

    #[test]
    fn a_command_runs_and_its_form_is_filled_in() {
        let bold = Act::Run(Command::Text(Format::Strong));
        assert_eq!(after("o|ne", &[bold]), "**o|ne**");
        assert!(after("o|ne", &[Act::Run(Command::Link)]).contains("](w)"));
    }

    #[test]
    fn all_is_undone_in_source_edit_after_a_click_below_the_text() {
        let path = scratch_file("acts-source", b"a\r\nb");
        for has_button in [false, true] {
            let mut rt = editing(&path, Some(1));
            let mut first = First::of(&rt);
            make(&mut rt, &Act::Press(pressed(Key::Down, false)));
            first.note(&rt);
            assert_eq!(first.caret, 4);
            for act in [Act::Paste("x\ny"), typed("z")] {
                make(&mut rt, &act);
                first.note(&rt);
            }
            let [left, top, _, height] = editor_rect(&rt);
            make(&mut rt, &Act::Click([left + 5.0, top + height + 100.0]));
            undo_all(&mut rt, first, has_button).expect("all is undone");
        }
    }

    #[test]
    fn an_undo_that_does_not_give_the_first_text_and_caret_is_found() {
        let undone = |change: fn(&mut First)| {
            let mut rt = open("on|e");
            let mut first = First::of(&rt);
            change(&mut first);
            make(&mut rt, &typed("x"));
            undo_all(&mut rt, first, false)
        };
        assert!(undone(|_| ()).is_ok());
        assert!(undone(|first| first.caret = 1).is_err());
        assert!(undone(|first| first.text.push('x')).is_err());
    }

    #[test]
    fn an_undo_without_the_keyboard_in_the_text_closes_an_open_row_and_nothing_else() {
        let mut rt = open("a|");
        let first = First::of(&rt);
        make(&mut rt, &typed("b"));
        make(&mut rt, &Act::Press(pressed(Key::Enter, false)));
        assert!(has_open_row(&rt));
        rt.update(|_, tx| tx.focus("mode-read", false));
        settle(&mut rt);
        go(&mut rt, Way::Undo, false);
        assert!(!has_open_row(&rt));
        assert_eq!((text(&rt), steps(&rt, Way::Undo)), ("ab", 1));
        make(&mut rt, &Act::Press(pressed(Key::Enter, false)));
        undo_all(&mut rt, first, false).expect("all is undone");
    }
}

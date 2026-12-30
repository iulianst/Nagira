//! How a person selects, and what they do with it.

use proptest::prelude::*;
use rune::{Ime, Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::super::keys::tests::shift;
use super::super::selected::Selected;
use super::super::tests::{page, text};
use super::cuts::places;
use crate::commands::Command;
use crate::document::undo::Way;
use crate::mode::Mode;
use crate::tests::helpers::{drag, primary};
use crate::{State, show_mode};

/// How something is selected.
#[derive(Clone, Debug)]
pub(super) enum Reach {
    /// From one place to another, which are counted.
    Places(usize, usize),
    Drag([f32; 2], [f32; 2]),
    ShiftClick([f32; 2]),
    Keys(Vec<(Key, bool)>),
    All,
}

/// What is done with it.
#[derive(Clone, Debug)]
pub(super) enum Act {
    Press(Key, bool),
    Cut,
    Paste(&'static str),
    /// Text of an input method, which is written or cancelled.
    Compose(bool),
    ChangeMode,
    Go(Way),
    /// A command, with the form filled in if it has one.
    Run(Command),
}

/// What the input method writes.
const COMPOSED: &str = "カ";

pub(super) fn reach() -> impl Strategy<Value = Reach> {
    let point = || (290.0_f32..860.0, 90.0_f32..500.0).prop_map(|(x, y)| [x, y]);
    let keys = [
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
    ];
    let keys = (
        prop::sample::select(keys.to_vec()),
        prop::bool::weighted(0.2),
    );
    prop_oneof![
        6 => (0..5000_usize, 0..5000_usize).prop_map(|(from, to)| Reach::Places(from, to)),
        1 => (point(), point()).prop_map(|(from, to)| Reach::Drag(from, to)),
        1 => point().prop_map(Reach::ShiftClick),
        2 => prop::collection::vec(keys, 1..6).prop_map(Reach::Keys),
        1 => Just(Reach::All),
    ]
}

pub(super) fn act() -> impl Strategy<Value = Act> {
    let keys = [
        (Key::Delete, false),
        (Key::Backspace, false),
        (Key::Text("ж".to_owned()), false),
        (Key::Enter, false),
        (Key::Enter, true),
        (Key::Tab, false),
        (Key::Tab, true),
    ];
    let pasted = ["ю", "ю\nя", "ю\r\n\r\nя", "ю\n"];
    prop_oneof![
        7 => prop::sample::select(keys.to_vec()).prop_map(|(key, shift)| Act::Press(key, shift)),
        1 => Just(Act::Cut),
        2 => prop::sample::select(pasted.to_vec()).prop_map(Act::Paste),
        2 => any::<bool>().prop_map(Act::Compose),
        1 => Just(Act::ChangeMode),
        1 => prop::sample::select(vec![Way::Undo, Way::Redo]).prop_map(Act::Go),
    ]
}

impl Reach {
    pub(super) fn select(self, rt: &mut Runtime<State>) {
        match self {
            Self::Places(from, to) => {
                let places = places(text(rt), &page(rt).split);
                if places.is_empty() {
                    return;
                }
                let [anchor, caret] = [from, to].map(|at| places[at % places.len()]);
                rt.update(move |s: &mut State, _| {
                    s.on_page(|page, doc| {
                        page.select_whole(doc.text(), Selected { anchor, caret });
                        page.settle(doc.text());
                        // Nothing else puts a caret inside a formula that is not open.
                        page.leave_closed(doc.text());
                        page.take_focus();
                    });
                });
            }
            Self::Drag(from, to) => drag(rt, from.into(), to.into()),
            Self::ShiftClick([x, y]) => {
                rt.physical_input(PhysicalInput::Modifiers(shift()));
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                finish(rt);
                rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
            }
            Self::Keys(keys) => {
                for (key, ctrl) in keys {
                    let mods = Mods {
                        shift: true,
                        ctrl,
                        ..Mods::default()
                    };
                    rt.key(KeyEvent { key, mods });
                    rt.frame(0.0);
                }
            }
            Self::All => {
                rt.key(primary('a'));
            }
        }
        finish(rt);
    }
}

impl Act {
    pub(super) fn make(&self, rt: &mut Runtime<State>) {
        match self {
            Self::Press(key, shift) => {
                let mods = Mods {
                    shift: *shift,
                    ..Mods::default()
                };
                rt.key(KeyEvent {
                    key: key.clone(),
                    mods,
                });
            }
            Self::Cut => {
                rt.key(primary('x'));
            }
            Self::Paste(new) => rt.paste(*new),
            Self::Compose(is_written) => {
                let composed = |text: &str| Ime::Preedit(text.into(), None, Vec::new());
                rt.ime(composed("か"));
                finish(rt);
                rt.ime(if *is_written {
                    Ime::Commit(COMPOSED.into())
                } else {
                    composed("")
                });
            }
            Self::ChangeMode => {
                for mode in [Mode::Source, Mode::Edit] {
                    rt.update(move |s, tx| show_mode(s, tx, mode));
                    finish(rt);
                }
            }
            Self::Go(way) => go(rt, *way),
            Self::Run(command) => run(rt, *command),
        }
        finish(rt);
    }

    /// What it puts in place of the selection.
    pub(super) fn new_text(&self) -> &str {
        match self {
            Self::Press(Key::Text(new), _) => new,
            Self::Paste(new) => new,
            Self::Compose(true) => COMPOSED,
            _ => "",
        }
    }

    /// Whether the selection stays.
    pub(super) fn keeps(&self) -> bool {
        self.is_tab() || self.is_format() || matches!(self, Self::ChangeMode)
    }

    /// Whether it only changes how text looks.
    pub(super) fn is_format(&self) -> bool {
        matches!(self, Self::Run(Command::Text(_)))
    }

    pub(super) fn is_tab(&self) -> bool {
        matches!(self, Self::Press(Key::Tab, _))
    }
}

/// Runs frames until nothing moves. Long ones, because a deletion slides the blocks below up.
pub(super) fn finish(rt: &mut Runtime<State>) {
    rt.frame(0.0);
    let mut frames = 0;
    while frames < 100 && rt.frame(0.5) {
        frames += 1;
    }
}

pub(super) fn go(rt: &mut Runtime<State>, way: Way) {
    let shortcut = if way == Way::Undo { 'z' } else { 'y' };
    rt.key(primary(shortcut));
    finish(rt);
}

/// Commands alone, for more of them than [`act`] has.
pub(super) fn command() -> impl Strategy<Value = Act> {
    prop::sample::select(Command::all().collect::<Vec<_>>()).prop_map(Act::Run)
}

/// Runs `command`, and fills in what its form has the caret in.
fn run(rt: &mut Runtime<State>, command: Command) {
    rt.update(move |s: &mut State, tx| command.run(s, tx));
    finish(rt);
    for key in [Key::Text("w".to_owned()), Key::Enter, Key::Escape] {
        if rt.state.dialog.is_none() {
            return;
        }
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        finish(rt);
    }
}

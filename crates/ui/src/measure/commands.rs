//! Times what the commands of Edit mode cost: to know which of them fit, and to run them over the whole document.

use std::time::Duration;

use rune::{Key, Mods, Runtime};

use super::{elapsed, press_with, put_caret, report, shortcut, text_of};
use crate::State;
use crate::commands::Command;

const RUNS: usize = 5;
const MOVES: usize = 60;

/// Times the commands. `middle` is a place halfway through the text.
pub(super) fn run(rt: &mut Runtime<State>, middle: usize) {
    let before = text_of(rt);
    put_caret(rt, middle);
    let moves: Vec<_> = (0..MOVES)
        .map(|_| press_with(rt, Key::Right, Mods::default()))
        .collect();
    report("a caret that moves", &moves);
    for command in Command::all() {
        over_all(rt, command);
    }
    if text_of(rt) != before {
        println!("the undos did not bring back the text");
    }
}

/// Runs `command` over all of the document and takes it back. Between the two, all is selected again: the toolbar
/// then has to look at every block, because each has what the command makes.
fn over_all(rt: &mut Runtime<State>, command: Command) {
    let before = text_of(rt);
    let (mut made, mut selected, mut undone) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..RUNS {
        select_all(rt);
        let time = elapsed(rt, |rt| rt.update(move |s, tx| command.run(s, tx)));
        if text_of(rt) == before {
            // It has a form, or nothing to do here.
            rt.update(|s, _| s.dialog = None);
            return;
        }
        made.push(time);
        put_caret(rt, 0);
        selected.push(select_all(rt));
        undone.push(press_with(rt, Key::Text("z".to_owned()), shortcut()));
    }
    report(&format!("{} over all", command.id()), &made);
    report("  and Select All then", &selected);
    report("  and its undo", &undone);
}

fn select_all(rt: &mut Runtime<State>) -> Duration {
    press_with(rt, Key::Text("a".to_owned()), shortcut())
}

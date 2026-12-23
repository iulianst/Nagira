//! Times what a selection over many blocks costs: to make it, to draw it while it changes, and to replace it.

use std::time::Duration;

use rune::{Key, Mods, Runtime};

use super::{FRAME_SECONDS, elapsed, press_with, put_caret, report, shortcut, text_of};
use crate::State;

const PRESSES: usize = 10;
const DRAG_FRAMES: usize = 60;
/// Frames of a drag held below the window, which scrolls the page.
const SCROLL_FRAMES: usize = 180;
/// Where a drag starts, in the text of the page.
const START: (f32, f32) = (500.0, 300.0);
const BELOW: f32 = 760.0;

/// Times the selection with the keys and the mouse. `middle` is a place halfway through the text.
pub(super) fn run(rt: &mut Runtime<State>, middle: usize) {
    // The copies stay out of the clipboard of the person who runs this.
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let before = text_of(rt);
    put_caret(rt, middle);
    report("a move of the mouse", &moves(rt));
    drags(rt);
    put_caret(rt, middle);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    let lines: Vec<_> = (0..DRAG_FRAMES)
        .map(|_| press_with(rt, Key::Down, shift))
        .collect();
    report("Shift+Down", &lines);
    report("Select All", &again(rt, &[], "a"));
    report("copy all", &again(rt, &["a"], "c"));
    let tab: Vec<_> = (0..PRESSES)
        .map(|_| {
            press_with(rt, Key::Text("a".to_owned()), shortcut());
            let time = press_with(rt, Key::Tab, Mods::default());
            press_with(rt, Key::Text("z".to_owned()), shortcut());
            time
        })
        .collect();
    report("Tab over all", &tab);
    replace(rt);
    if text_of(rt) != before {
        println!("the undos did not bring back the text");
    }
}

/// The time of a shortcut, each after the shortcuts `first`.
fn again(rt: &mut Runtime<State>, first: &[&str], timed: &str) -> Vec<Duration> {
    (0..PRESSES)
        .map(|_| {
            for key in first {
                press_with(rt, Key::Text((*key).to_owned()), shortcut());
            }
            press_with(rt, Key::Text(timed.to_owned()), shortcut())
        })
        .collect()
}

/// Deletes all and types over all, each taken back.
fn replace(rt: &mut Runtime<State>) {
    for (name, key) in [
        ("delete all", Key::Delete),
        ("a letter over all", Key::Text("x".to_owned())),
    ] {
        let mut undos = Vec::new();
        let times: Vec<_> = (0..PRESSES)
            .map(|_| {
                press_with(rt, Key::Text("a".to_owned()), shortcut());
                let time = press_with(rt, key.clone(), Mods::default());
                undos.push(press_with(rt, Key::Text("z".to_owned()), shortcut()));
                time
            })
            .collect();
        report(name, &times);
        report("  and its undo", &undos);
    }
}

/// Moves the mouse over the text without a button.
fn moves(rt: &mut Runtime<State>) -> Vec<Duration> {
    (0..DRAG_FRAMES)
        .map(|step| {
            elapsed(rt, |rt| {
                rt.pointer_move(START.0, START.1 + step as f32 * 5.0);
            })
        })
        .collect()
}

/// Drags in view, then below the window, where the page scrolls and the selection grows.
fn drags(rt: &mut Runtime<State>) {
    rt.pointer_move(START.0, START.1);
    rt.pointer_down(START.0, START.1);
    rt.frame(FRAME_SECONDS);
    report("a drag in view", &moves(rt));
    rt.pointer_move(START.0, BELOW);
    let scrolled: Vec<_> = (0..SCROLL_FRAMES).map(|_| elapsed(rt, |_| ())).collect();
    report("a drag that scrolls", &scrolled);
    let range = rt.state.page.as_ref().map(|page| page.ends().range());
    println!(
        "  selected {} bytes",
        range.map_or(0, |range| range.end - range.start)
    );
    rt.pointer_up(START.0, BELOW);
    rt.frame(FRAME_SECONDS);
}

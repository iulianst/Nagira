//! Times letters typed in a box of a large flowchart in Edit mode, and how soon the new drawing shows. Then it holds the
//! memory after many keys against that after a few, and times the other changes of a chart.

use std::fmt::Display;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rune::{Key, Runtime};

use super::{
    FRAME_SECONDS, IDLE_FRAMES, SIZE, TYPED_LETTERS, elapsed, env, press, press_with, report,
    report_peak_memory, shortcut, typed,
};
use crate::changes::poll;
use crate::mode::Mode;
use crate::{State, view};

/// The most frames that a page gets to become still.
const SETTLE_FRAMES: usize = 240;
/// How often a box is added and deleted again.
const ADDED_BOXES: usize = 20;
/// More than the code of any flowchart may have.
const LARGE_PASTE: usize = 10 * 1024 * 1024;
/// The keys after which the memory is told.
const KEYS: [usize; 2] = [100, 1_000];

/// Loads a document that begins with a flowchart, and types in the first box of that. Each letter is typed once the
/// drawing of the last one shows. Prints the measures under `label`.
///
/// # Errors
///
/// Returns the error of `load`; nothing is printed then.
pub fn run_flowchart<E: Display>(
    label: &str,
    load: impl FnOnce() -> Result<State, E>,
) -> Result<(), E> {
    let mut state = load()?;
    let (woken, wakes) = mpsc::channel();
    state.diagrams.start(Arc::new(move || {
        // Nobody waits any more once the measure is over.
        let _ = woken.send(Instant::now());
    }));
    state.mode = Mode::Edit;
    state.open_page();
    let mut rt = Runtime::new(state, view, SIZE, env());
    rt.poll = Some(poll);
    settle(&mut rt);
    wait(&mut rt, &wakes);
    println!("letters in a flowchart: {label}");
    // Onto the first box, and into its text.
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Enter);
    let (mut keys, mut shown, mut frames) = (Vec::new(), Vec::new(), Vec::new());
    let before = rt.state.doc.as_ref().map_or(0, |doc| doc.text().len());
    for _ in 0..TYPED_LETTERS {
        let started = Instant::now();
        keys.push(typed(&mut rt, "a"));
        frames.extend(wait(&mut rt, &wakes));
        shown.push(started.elapsed());
        settle(&mut rt);
    }
    report("a letter and its frame", &keys);
    report("until the new drawing shows", &shown);
    report("the frame with the new drawing", &frames);
    let after = rt.state.doc.as_ref().map_or(0, |doc| doc.text().len());
    println!("letters written: {}", after - before);
    // The system tells only the most memory there ever was, so the large paste comes after it.
    many_keys(&mut rt, &wakes);
    other_changes(&mut rt, &wakes);
    Ok(())
}

/// A box added and deleted, a paste that is too large, and the frames while nothing happens.
fn other_changes(rt: &mut Runtime<State>, wakes: &mpsc::Receiver<Instant>) {
    press(rt, Key::Escape);
    let (mut added, mut deleted) = (Vec::new(), Vec::new());
    for _ in 0..ADDED_BOXES {
        added.push(press_with(rt, Key::Enter, shortcut()));
        wait(rt, wakes);
        settle(rt);
        deleted.push(press(rt, Key::Delete));
        wait(rt, wakes);
        settle(rt);
        // Onto the first box again.
        press(rt, Key::Escape);
        press(rt, Key::Enter);
    }
    report("a new box and its frame", &added);
    report("a deleted box and its frame", &deleted);
    let length = |rt: &Runtime<State>| rt.state.doc.as_ref().map_or(0, |doc| doc.text().len());
    let before = length(rt);
    let large = "a".repeat(LARGE_PASTE);
    report("a paste of 10 MB", &[elapsed(rt, |rt| rt.paste(&large))]);
    println!("bytes written by it: {}", length(rt) - before);
    settle(rt);
    let still = (0..IDLE_FRAMES)
        .map(|_| elapsed(rt, |_| ()))
        .collect::<Vec<_>>();
    report("idle frames with a box selected", &still);
}

/// Letters that are typed in the open text and taken back.
fn many_keys(rt: &mut Runtime<State>, wakes: &mpsc::Receiver<Instant>) {
    for at in 1..=KEYS[1] {
        let key = if at % 2 == 1 {
            Key::Text("b".to_owned())
        } else {
            Key::Backspace
        };
        press(rt, key);
        wait(rt, wakes);
        if KEYS.contains(&at) {
            println!("after {at} keys");
            report_peak_memory();
        }
    }
}

/// Waits until the drawing is there. Gives the time of each frame that took something.
fn wait(rt: &mut Runtime<State>, wakes: &mpsc::Receiver<Instant>) -> Vec<Duration> {
    let mut frames = Vec::new();
    while rt.state.diagrams.is_asking() {
        // One that waits for a pause needs frames, and not a wake.
        let _ = wakes.recv_timeout(Duration::from_millis(5));
        let started = Instant::now();
        rt.frame(FRAME_SECONDS);
        frames.push(started.elapsed());
    }
    frames
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..SETTLE_FRAMES {
        if !rt.frame(FRAME_SECONDS) {
            return;
        }
    }
}

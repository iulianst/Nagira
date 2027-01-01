//! Times letters typed in a box of a large flowchart in Edit mode, and how soon the new drawing shows.

use std::fmt::Display;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rune::{Key, Runtime};

use super::{FRAME_SECONDS, SIZE, TYPED_LETTERS, env, press, report, typed};
use crate::changes::poll;
use crate::mode::Mode;
use crate::{State, view};

/// The most frames that a page gets to become still.
const SETTLE_FRAMES: usize = 240;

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
    Ok(())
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

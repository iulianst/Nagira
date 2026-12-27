//! Times the diagrams of a document: until all are drawn, the frames that show them, and the page when it is still.

use std::fmt::Display;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use nagira_render::{Item, Role};
use rune::Runtime;

use super::{
    DOC_KEY, FRAME_SECONDS, IDLE_FRAMES, SIZE, STEADY_STEP, elapsed, env, ms, report,
    report_peak_memory,
};
use crate::changes::poll;
use crate::{State, view};

/// How far the page goes down at a time until all is drawn, in points. Less than its height, so no diagram is missed.
const STOP: f32 = 350.0;

/// The most frames that a page gets to become still.
const SETTLE_FRAMES: usize = 240;

/// The steps of the zoom that are timed at the top of the page, one after the other.
const ZOOM_STEPS: [i32; 8] = [1, 2, 3, 4, 3, 2, 1, 0];

/// What it took to draw all diagrams.
#[derive(Default)]
struct Drawing {
    /// Until the last one has arrived, or is given up.
    last: Duration,
    frames: Vec<Duration>,
}

/// Loads a document with `load`, then times its diagrams. Prints the measures under `label`.
///
/// # Errors
///
/// Returns the error of `load`; nothing is printed then.
pub fn run_diagrams<E: Display>(
    label: &str,
    load: impl FnOnce() -> Result<State, E>,
) -> Result<(), E> {
    let mut state = load()?;
    let count = state.items.iter().filter(|item| is_diagram(item)).count();
    let (woken, wakes) = mpsc::channel();
    let started = Instant::now();
    state.diagrams.start(Arc::new(move || {
        // Nobody waits any more once the measure is over.
        let _ = woken.send(started.elapsed());
    }));
    let mut rt = Runtime::new(state, view, SIZE, env());
    rt.poll = Some(poll);
    rt.frame(0.0);
    let drawing = draw_all(&mut rt, &wakes);
    let back = scroll_back(&mut rt);
    let drawn = rt.state.diagrams.drawn();
    println!("diagrams: {label} ({drawn} of {count} drawn)");
    println!("until the last one: {:.1} ms", ms(drawing.last));
    report("frames until then", &drawing.frames);
    report("steady scroll back", &back);
    let mut settled = Vec::new();
    let zooms = ZOOM_STEPS.map(|steps| {
        let step = zoom_to(&mut rt, steps);
        settle(&mut rt, &mut settled);
        step
    });
    report("zoom steps", &zooms);
    report("frames after a zoom step", &settled);
    report_idle(&mut rt);
    let frames = drawing
        .frames
        .iter()
        .chain(&back)
        .chain(&zooms)
        .chain(&settled);
    if let Some(longest) = frames.max() {
        println!("longest frame: {:.2} ms", ms(*longest));
    }
    if drawn < count {
        // The threads left behind hold the other end of the channel, and the state does.
        drop(rt);
        while wakes.recv().is_ok() {}
        println!("until the engine is done: {:.1} ms", ms(started.elapsed()));
    }
    report_peak_memory();
    Ok(())
}

fn is_diagram(item: &Item) -> bool {
    matches!(item, Item::Row(row) if row.role == Role::Diagram)
}

/// Goes down to the end of the page, and waits at each stop until the diagrams there are drawn.
///
/// Any frame can take a drawing, so the time of each comes from the waker.
fn draw_all(rt: &mut Runtime<State>, wakes: &mpsc::Receiver<Duration>) -> Drawing {
    let mut drawing = Drawing::default();
    loop {
        settle(rt, &mut drawing.frames);
        while rt.state.diagrams.is_asking()
            && let Ok(at) = wakes.recv()
        {
            drawing.last = at;
            settle(rt, &mut drawing.frames);
        }
        let y = rt.state.scroll_y;
        if y >= rt.state.scroll_max_y {
            drawing.last = wakes.try_iter().last().unwrap_or(drawing.last);
            return drawing;
        }
        drawing.frames.push(scroll_to(rt, y + STOP));
    }
}

/// Goes from the end of the page to its top, which builds each row once more.
fn scroll_back(rt: &mut Runtime<State>) -> Vec<Duration> {
    let steps = (rt.state.scroll_max_y / STEADY_STEP).ceil().max(1.0) as usize;
    let mut frames: Vec<_> = (0..steps)
        .rev()
        .map(|step| scroll_to(rt, step as f32 * STEADY_STEP))
        .collect();
    settle(rt, &mut frames);
    frames
}

/// The time of a scroll to `y` and its frame.
fn scroll_to(rt: &mut Runtime<State>, y: f32) -> Duration {
    elapsed(rt, |rt| {
        rt.update(move |_, tx| tx.scroll_to_y(DOC_KEY, y));
    })
}

/// The time of the zoom to `steps` and its frame.
fn zoom_to(rt: &mut Runtime<State>, steps: i32) -> Duration {
    elapsed(rt, |rt| rt.update(move |s, _| s.font_steps = steps))
}

/// Adds the times of the frames until the page asks for no other.
fn settle(rt: &mut Runtime<State>, frames: &mut Vec<Duration>) {
    for _ in 0..SETTLE_FRAMES {
        let (time, asks) = frame(rt);
        frames.push(time);
        if !asks {
            return;
        }
    }
}

/// Times a page that is still, and counts how often it asks for another frame, which it should not.
fn report_idle(rt: &mut Runtime<State>) {
    let (times, asks): (Vec<_>, Vec<_>) = (0..IDLE_FRAMES).map(|_| frame(rt)).unzip();
    report("idle frames", &times);
    let asked = asks.into_iter().filter(|asks| *asks).count();
    println!("frames asked for when idle: {asked}");
}

/// The time of a frame, and whether it asks for another.
fn frame(rt: &mut Runtime<State>) -> (Duration, bool) {
    let started = Instant::now();
    let asks = rt.frame(FRAME_SECONDS);
    (started.elapsed(), asks)
}

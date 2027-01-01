//! Headless timings of the viewer: the load, the first frame, a drawn idle frame, a steady scroll and a
//! fling, and the peak memory of the process where the system reports it. Each measure is printed on
//! its own line, so the desktop example and the Android build (logcat, tag `Rune`) show the same numbers.
//! The method is in `docs/performance.md`.

mod commands;
mod diagrams;
mod flowchart;
mod links;
mod selection;

use std::fmt::Display;
use std::time::{Duration, Instant};

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::document::undo::Way;
use crate::mode::Mode;
use crate::undo::travel;
use crate::{State, poll, view};

pub use diagrams::run_diagrams;
pub use flowchart::run_flowchart;
pub use links::run_links;

/// The size the document is laid out in, in points.
const SIZE: (f32, f32) = (900.0, 700.0);
/// Frame time at 60 fps, passed to each frame.
const FRAME_SECONDS: f64 = 1.0 / 60.0;
const IDLE_FRAMES: usize = 30;
const STEADY_STEP: f32 = 60.0;
const STEADY_FRAMES: usize = 60;
const FLING_STEP: f32 = 5000.0;
const FLING_FRAMES: usize = 30;
const TYPED_LETTERS: usize = 60;
const FAR_UNDOS: usize = 10;
const HISTORY_STEPS: usize = 1_000;
const DOC_KEY: &str = "doc";

/// Loads a document with `load`, then times the viewer on it. Prints the measures under `label`.
///
/// # Errors
///
/// Returns the error of `load`; nothing is printed then.
pub fn run<E: Display>(label: &str, load: impl FnOnce() -> Result<State, E>) -> Result<(), E> {
    let started = Instant::now();
    let state = load()?;
    let items = state.items.len();
    let load_time = started.elapsed();
    let mut rt = Runtime::new(state, view, SIZE, env());
    rt.poll = Some(poll);
    rt.frame(0.0);
    println!("document: {label} ({items} display items)");
    println!(
        "load {:.1} ms; first frame incl. setup {:.1} ms",
        ms(load_time),
        ms(started.elapsed())
    );
    report("idle frames", &idle(&mut rt));
    report(
        "steady scroll",
        &scroll(&mut rt, STEADY_STEP, STEADY_FRAMES),
    );
    report("fling", &scroll(&mut rt, FLING_STEP, FLING_FRAMES));
    report_peak_memory();
    Ok(())
}

/// Prints the peak memory of the process, where the system reports it.
fn report_peak_memory() {
    if let Some(kb) = nagira_platform::peak_memory_kb() {
        println!("peak memory: {:.1} MB", kb as f64 / 1024.0);
    }
}

/// Loads a document with `load`, then times Edit mode on it. Prints the measures under `label`.
///
/// # Errors
///
/// Returns the error of `load`; nothing is printed then.
pub fn run_edit<E: Display>(label: &str, load: impl FnOnce() -> Result<State, E>) -> Result<(), E> {
    let mut state = load()?;
    let started = Instant::now();
    state.mode = Mode::Edit;
    state.open_page();
    let mut rt = Runtime::new(state, view, SIZE, env());
    rt.poll = Some(poll);
    rt.frame(0.0);
    println!("document in Edit mode: {label}");
    println!(
        "first frame incl. the split {:.1} ms",
        ms(started.elapsed())
    );
    report("idle frames", &idle(&mut rt));
    let steady = scroll(&mut rt, STEADY_STEP, STEADY_FRAMES);
    report("steady scroll", &steady);
    report("fling", &scroll(&mut rt, FLING_STEP, FLING_FRAMES));
    let end = rt.state.doc.as_ref().map_or(0, |doc| doc.text().len());
    put_caret(&mut rt, end / 2);
    let letters: Vec<_> = (0..TYPED_LETTERS).map(|_| typed(&mut rt, "a")).collect();
    report("a letter in the middle", &letters);
    undo_steps(&mut rt, end / 2);
    selection::run(&mut rt, end / 2);
    commands::run(&mut rt, end / 2);
    put_caret(&mut rt, 0);
    for key in [Key::End, Key::Enter] {
        press(&mut rt, key);
    }
    let ticks: Vec<_> = (0..3).map(|_| typed(&mut rt, "`")).collect();
    if let Some(fence) = ticks.last() {
        println!("a fence at the top: {:.2} ms", ms(*fence));
    }
    Ok(())
}

/// Times undo with the keys, near the caret and far from it, and all the steps of a full history at once.
fn undo_steps(rt: &mut Runtime<State>, middle: usize) {
    let before = text_of(rt);
    type_steps(rt, TYPED_LETTERS);
    let near: Vec<_> = (0..TYPED_LETTERS).map(|_| undo(rt)).collect();
    report("an undo in the middle", &near);
    let far: Vec<_> = (0..FAR_UNDOS)
        .map(|_| {
            put_caret(rt, middle);
            type_steps(rt, 1);
            put_caret(rt, 0);
            undo(rt)
        })
        .collect();
    report("an undo from the top", &far);
    put_caret(rt, middle);
    type_steps(rt, HISTORY_STEPS);
    let started = Instant::now();
    rt.update(|s, tx| travel(s, tx, Way::Undo, HISTORY_STEPS));
    rt.frame(FRAME_SECONDS);
    println!(
        "{HISTORY_STEPS} undos at once: {:.2} ms",
        ms(started.elapsed())
    );
    // Timing keys that undid nothing would pass for a result.
    if text_of(rt) != before {
        println!("the undos did not bring back the text");
    }
}

fn text_of(rt: &Runtime<State>) -> Option<String> {
    let doc = rt.state.doc.as_ref()?;
    Some(doc.text().to_owned())
}

/// Types letters, each a step of its own.
fn type_steps(rt: &mut Runtime<State>, count: usize) {
    for _ in 0..count {
        if let Some(doc) = &mut rt.state.doc {
            doc.end_run();
        }
        typed(rt, "a");
    }
}

/// The time from the undo keys to the frame that shows what they did.
fn undo(rt: &mut Runtime<State>) -> Duration {
    press_with(rt, Key::Text("z".to_owned()), shortcut())
}

/// The keys held for a shortcut of the system.
fn shortcut() -> Mods {
    let is_mac = cfg!(target_os = "macos");
    Mods {
        cmd: true,
        ctrl: !is_mac,
        logo: is_mac,
        ..Mods::default()
    }
}

fn env() -> Env {
    Env {
        system_dark: false,
        scale: 2.0,
    }
}

/// Puts the caret in the block nearest to `caret`, with the block in view.
fn put_caret(rt: &mut Runtime<State>, caret: usize) {
    rt.update(move |s, tx| {
        s.on_page(|page, doc| {
            page.set_caret(doc.text(), caret as u32);
            page.take_focus();
        });
        s.reveal_page_caret(tx);
    });
    for _ in 0..3 {
        rt.frame(FRAME_SECONDS);
    }
}

fn typed(rt: &mut Runtime<State>, text: &str) -> Duration {
    press(rt, Key::Text(text.to_owned()))
}

/// The time from a key to the frame that shows what it did.
fn press(rt: &mut Runtime<State>, key: Key) -> Duration {
    press_with(rt, key, Mods::default())
}

fn press_with(rt: &mut Runtime<State>, key: Key, mods: Mods) -> Duration {
    elapsed(rt, |rt| {
        rt.key(KeyEvent { key, mods });
    })
}

/// The time of `act` and the frame that shows what it did.
fn elapsed(rt: &mut Runtime<State>, act: impl FnOnce(&mut Runtime<State>)) -> Duration {
    let started = Instant::now();
    act(rt);
    rt.frame(FRAME_SECONDS);
    started.elapsed()
}

fn idle(rt: &mut Runtime<State>) -> Vec<Duration> {
    rt.update(|_, tx| tx.scroll_to_y(DOC_KEY, 0.0));
    rt.frame(0.0);
    (0..IDLE_FRAMES)
        .map(|_| {
            let started = Instant::now();
            rt.frame(FRAME_SECONDS);
            started.elapsed()
        })
        .collect()
}

fn scroll(rt: &mut Runtime<State>, step: f32, frames: usize) -> Vec<Duration> {
    rt.update(|_, tx| tx.scroll_to_y(DOC_KEY, 0.0));
    rt.frame(0.0);
    (1..=frames)
        .map(|frame| {
            let y = step * frame as f32;
            rt.update(move |_, tx| tx.scroll_to_y(DOC_KEY, y));
            let started = Instant::now();
            rt.frame(FRAME_SECONDS);
            started.elapsed()
        })
        .collect()
}

fn report(label: &str, times: &[Duration]) {
    let mut sorted = times.to_vec();
    sorted.sort();
    println!(
        "{label}: {} frames, p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        sorted.len(),
        ms(percentile(&sorted, 50)),
        ms(percentile(&sorted, 95)),
        ms(percentile(&sorted, 100))
    );
}

/// The value at `pct` percent of the sorted `times`, taking the lower sample when none is exact.
fn percentile(sorted: &[Duration], pct: usize) -> Duration {
    sorted[(sorted.len() - 1) * pct / 100]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percentile_picks_the_sample_at_its_rank() {
        let sorted: Vec<Duration> = (1..=10).map(Duration::from_millis).collect();
        assert_eq!(percentile(&sorted, 0), Duration::from_millis(1));
        assert_eq!(percentile(&sorted, 50), Duration::from_millis(5));
        assert_eq!(percentile(&sorted, 95), Duration::from_millis(9));
        assert_eq!(percentile(&sorted, 100), Duration::from_millis(10));
    }
}

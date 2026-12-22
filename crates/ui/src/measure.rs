//! Headless timings of the viewer: the load, the first frame, a drawn idle frame, a steady scroll and a
//! fling, and the peak memory of the process where the system reports it. Each measure is printed on
//! its own line, so the desktop example and the Android build (logcat, tag `Rune`) show the same numbers.
//! The method is in `docs/performance.md`.

use std::fmt::Display;
use std::time::{Duration, Instant};

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::mode::Mode;
use crate::{State, view};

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
    if let Some(kb) = nagira_platform::peak_memory_kb() {
        println!("peak memory: {:.1} MB", kb as f64 / 1024.0);
    }
    Ok(())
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
    let started = Instant::now();
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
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

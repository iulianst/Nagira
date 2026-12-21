//! Headless timings of the viewer on one document: the first frame, idle frames, a steady scroll and a
//! fling. Run in release: `cargo run --release -p nagira-ui --example measure -- <file.md>`. Defaults
//! to the stress document. The working set is read from the process by the caller.

use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nagira_ui::{State, view};
use rune::{Env, Runtime};

const SIZE: (f32, f32) = (900.0, 700.0);
const FRAME_SECONDS: f64 = 1.0 / 60.0;
const IDLE_FRAMES: usize = 30;
const STEADY_STEP: f32 = 60.0;
const STEADY_FRAMES: usize = 60;
const FLING_STEP: f32 = 5000.0;
const FLING_FRAMES: usize = 30;
const DOC_KEY: &str = "doc";

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/stress/stress-20k.md")
        },
        PathBuf::from,
    );
    let env = Env {
        system_dark: false,
        scale: 2.0,
    };

    let started = Instant::now();
    let state = nagira_ui::startup(Some(&path), None, None)?;
    let items = state.items.len();
    let load = started.elapsed();
    let mut rt = Runtime::new(state, view, SIZE, env);
    rt.frame(0.0);
    println!("document: {} ({items} display items)", path.display());
    println!(
        "load {:.1} ms; first frame incl. setup {:.1} ms",
        ms(load),
        ms(started.elapsed())
    );

    report("idle frames", &idle(&mut rt));
    report(
        "steady scroll",
        &scroll(&mut rt, STEADY_STEP, STEADY_FRAMES),
    );
    report("fling", &scroll(&mut rt, FLING_STEP, FLING_FRAMES));
    Ok(())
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
    let pick = |pct: usize| sorted[(sorted.len() - 1) * pct / 100];
    println!(
        "{label}: {} frames, p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        sorted.len(),
        ms(pick(50)),
        ms(pick(95)),
        ms(pick(100))
    );
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

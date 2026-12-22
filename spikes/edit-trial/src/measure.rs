//! Headless timings of the page with one writable block, for each way to draw the other blocks.

use std::time::{Duration, Instant};

use edit_trial_spike::page::{Others, PAGE_KEY, Page, field_key, view};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

const SIZE: (f32, f32) = (900.0, 700.0);
const FRAME_SECONDS: f64 = 1.0 / 60.0;
const IDLE_FRAMES: usize = 120;
/// Points moved per frame, and frames.
const SCROLL_STEP: f32 = 60.0;
const SCROLL_FRAMES: usize = 300;
const TYPED: usize = 100;

pub fn run(source: &str) {
    println!("lines: {}", source.lines().count());
    // Twice, so that a cost paid only by the first run shows.
    for others in [
        Others::Writable,
        Others::ReadOnly,
        Others::Writable,
        Others::ReadOnly,
    ] {
        measure(source, others);
    }
}

fn measure(source: &str, others: Others) {
    let env = Env {
        system_dark: false,
        scale: 2.0,
    };
    let started = Instant::now();
    let page = Page::new(source, others);
    let opened = started.elapsed();
    let mut rt = Runtime::new(page, view, SIZE, env);
    rt.frame(0.0);
    println!(
        "\n{others:?}: {} blocks, first frame {:.1} ms, of which splitting {:.1} ms",
        rt.state.blocks.len(),
        ms(started.elapsed()),
        ms(opened)
    );
    assert_eq!(rt.state.source(), source);
    rt.click(&field_key(0));
    rt.frame(1.0);
    assert_eq!(rt.state.active, Some(0));

    report("idle", &time(&mut rt, IDLE_FRAMES, |_, _| {}));
    let scrolled = time(&mut rt, SCROLL_FRAMES, |rt, frame| {
        let y = SCROLL_STEP * (frame + 1) as f32;
        rt.update(move |_, tx| tx.scroll_to_y(PAGE_KEY, y));
    });
    report("scroll", &scrolled);
    // The window moves in the frame after the scroll.
    rt.frame(FRAME_SECONDS);
    let mounted = rt
        .elements()
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("block-")))
        .count();
    let window = rt.state.window();
    println!("  mounted: {mounted} fields, window {window:?}");
    assert!(window.start > 0, "the page scrolled");
    assert_eq!(mounted, window.len() + 1, "the window and the active block");

    rt.update(|_, tx| tx.scroll_to_y(PAGE_KEY, 0.0));
    rt.frame(1.0);
    rt.frame(1.0);
    let typed = time(&mut rt, TYPED, |rt, _| {
        rt.key(KeyEvent {
            key: Key::Text("x".into()),
            mods: Mods::default(),
        });
    });
    report("typing", &typed);
    assert_eq!(rt.state.source().len(), source.len() + TYPED);
}

fn time(
    rt: &mut Runtime<Page>,
    frames: usize,
    before: impl Fn(&mut Runtime<Page>, usize),
) -> Vec<Duration> {
    (0..frames)
        .map(|frame| {
            let started = Instant::now();
            before(rt, frame);
            rt.frame(FRAME_SECONDS);
            started.elapsed()
        })
        .collect()
}

fn report(label: &str, times: &[Duration]) {
    let mut sorted = times.to_vec();
    sorted.sort();
    let pick = |pct: usize| ms(sorted[(sorted.len() - 1) * pct / 100]);
    println!(
        "  {label}: {} frames, p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms",
        sorted.len(),
        pick(50),
        pick(95),
        pick(100)
    );
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

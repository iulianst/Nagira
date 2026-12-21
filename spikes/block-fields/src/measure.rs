//! Headless timings: the first frame and the frames of a scroll, for one field per block and for
//! the single field of spike 2, on the same document.

use std::time::{Duration, Instant};

use block_fields_spike::{Doc, view as block_view};
use live_preview_spike::{State as Whole, view as whole_view};
use rune::{Env, Runtime};

const SIZE: (f32, f32) = (900.0, 700.0);
/// Frame time at 60 fps, passed to each frame.
const FRAME_SECONDS: f64 = 1.0 / 60.0;
/// Frames with nothing changing.
const IDLE_FRAMES: usize = 30;
/// A steady scroll: points moved per frame, and frames.
const STEADY_STEP: f32 = 60.0;
const STEADY_FRAMES: usize = 60;
/// A fling: points moved per frame, and frames.
const FLING_STEP: f32 = 5000.0;
const FLING_FRAMES: usize = 30;
/// The key of the scroll viewport in the block layout.
const DOC_KEY: &str = "doc";

fn env() -> Env {
    Env {
        system_dark: false,
        scale: 2.0,
    }
}

pub fn run(source: &str) {
    let started = Instant::now();
    let doc = Doc::new(source);
    let blocks = doc.blocks.len();
    println!(
        "round trip: the joined blocks equal the source: {}",
        doc.text() == source
    );
    let mut rt = Runtime::new(doc, block_view, SIZE, env());
    rt.frame(0.0);
    println!(
        "blocks: {blocks} fields; first frame incl. setup {:.1} ms",
        ms(started.elapsed())
    );
    assert!(rt.find(DOC_KEY).is_some(), "the scroll viewport is mounted");

    report("idle frames", &idle(&mut rt));
    report(
        "steady scroll",
        &scroll(&mut rt, STEADY_STEP, STEADY_FRAMES),
    );
    check_mounted(&rt, source, STEADY_STEP * STEADY_FRAMES as f32);
    report("fling", &scroll(&mut rt, FLING_STEP, FLING_FRAMES));
    check_mounted(&rt, source, FLING_STEP * FLING_FRAMES as f32);
    rt.frame(0.0);
    check_mounted(&rt, source, FLING_STEP * FLING_FRAMES as f32);

    let started = Instant::now();
    let mut plain = Runtime::new(Doc::new(source), plain_view, SIZE, env());
    plain.frame(0.0);
    println!(
        "plain text per block: first frame incl. setup {:.1} ms",
        ms(started.elapsed())
    );
    report(
        "plain steady scroll",
        &scroll(&mut plain, STEADY_STEP, STEADY_FRAMES),
    );

    let started = Instant::now();
    let mut bare = Runtime::new(Doc::new(source), bare_view, SIZE, env());
    bare.frame(0.0);
    println!(
        "bare text input per block: first frame incl. setup {:.1} ms",
        ms(started.elapsed())
    );
    report(
        "bare steady scroll",
        &scroll(&mut bare, STEADY_STEP, STEADY_FRAMES),
    );

    let started = Instant::now();
    let mut whole = Runtime::new(Whole::new(source), whole_view, SIZE, env());
    whole.frame(0.0);
    println!(
        "single field (spike 2): first frame incl. setup {:.1} ms",
        ms(started.elapsed())
    );
}

/// The block layout with plain text per block: no field, to separate the cost of a text input from
/// the cost of many children.
fn plain_view(doc: &Doc, _: &mut rune::Cx<Doc>) -> rune::El {
    use rune::{col, text};
    let blocks: Vec<rune::El> = doc
        .blocks
        .iter()
        .map(|block| text(block.edit.text.clone()).w_full())
        .collect();
    col()
        .key(DOC_KEY)
        .w_full()
        .h_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .children(blocks)
}

/// One bare text input per block: no overlay, no handlers, no labels.
fn bare_view(doc: &Doc, _: &mut rune::Cx<Doc>) -> rune::El {
    use rune::{TextStyle, col, text_input};
    let blocks: Vec<rune::El> = doc
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| {
            text_input(&block.edit, TextStyle::new(16.0, 400.0))
                .key(format!("bare-{index}"))
                .w_full()
        })
        .collect();
    col()
        .key(DOC_KEY)
        .w_full()
        .h_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .children(blocks)
}

/// Frames with no change, at the top of the document.
fn idle(rt: &mut Runtime<Doc>) -> Vec<Duration> {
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

/// Checks the window at scroll offset `y`: the mounted fields must hold the block at `y`, and their
/// real heights are compared with the estimate. Prints both.
fn check_mounted(rt: &Runtime<Doc>, source: &str, y: f32) {
    let probe = Doc::new(source);
    let mut mounted: Vec<(usize, [f32; 4])> = rt
        .elements()
        .iter()
        .filter_map(|e| {
            let index = e.key.as_deref()?.strip_prefix("block-")?.parse().ok()?;
            Some((index, e.rect))
        })
        .collect();
    mounted.sort_by_key(|(index, _)| *index);
    let (Some(first), Some(last)) = (mounted.first(), mounted.last()) else {
        println!("mounted: no block fields");
        return;
    };
    let at = probe.block_at(y);
    let holds = (first.0..=last.0).contains(&at);
    let ratios: Vec<f32> = mounted
        .iter()
        .map(|(index, rect)| {
            let estimate = block_fields_spike::estimated_height(&probe.blocks[*index].edit.text);
            rect[3] / estimate
        })
        .collect();
    let mean = ratios.iter().sum::<f32>() / ratios.len() as f32;
    println!(
        "mounted: {} fields, blocks {}..={}, holds the scroll position's block {at}: {holds}; real/estimated height mean {mean:.2}",
        mounted.len(),
        first.0,
        last.0
    );
}

/// Scrolls from the top by `step` points a frame, timing each frame. Returns the frame times.
fn scroll(rt: &mut Runtime<Doc>, step: f32, frames: usize) -> Vec<Duration> {
    rt.update(|_, tx| tx.scroll_to_y(DOC_KEY, 0.0));
    rt.frame(0.0);
    let mut times = Vec::with_capacity(frames);
    for frame in 1..=frames {
        let y = step * frame as f32;
        rt.update(move |_, tx| tx.scroll_to_y(DOC_KEY, y));
        let started = Instant::now();
        rt.frame(FRAME_SECONDS);
        times.push(started.elapsed());
    }
    times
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

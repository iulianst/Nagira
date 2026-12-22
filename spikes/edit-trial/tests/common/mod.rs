//! Driving a page without a window, and rendering it to pixels.
#![allow(dead_code)] // Each test file uses its own part.

use edit_trial_spike::page::{Others, Page, field_key, view};
use rune::render::cpu_boot::{CpuPainter, Scene, Target, attach_text};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

pub const WIDTH: f32 = 360.0;
pub const HEIGHT: f32 = 640.0;
const SCALE: f32 = 2.0;

pub fn open(source: &str, others: Others) -> Runtime<Page> {
    open_page(Page::new(source, others))
}

pub fn open_page(page: Page) -> Runtime<Page> {
    let env = Env {
        system_dark: false,
        scale: SCALE,
    };
    let mut rt = Runtime::new(page, view, (WIDTH, HEIGHT), env);
    attach_text(&mut rt.text.atlas);
    settle(&mut rt);
    rt
}

pub fn settle(rt: &mut Runtime<Page>) {
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
}

/// Clicks the block and puts the caret at a byte of its source.
pub fn put_caret(rt: &mut Runtime<Page>, id: u64, at: usize) {
    rt.click(&field_key(id));
    settle(rt);
    rt.update(move |page, _| {
        let block = page.block_mut(id).expect("the block");
        block.text.edit.set_caret(at);
        block.text.refresh();
    });
    settle(rt);
}

pub fn press(rt: &mut Runtime<Page>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

pub fn pixels(rt: &mut Runtime<Page>) -> Vec<u8> {
    let size = ((WIDTH * SCALE) as u32, (HEIGHT * SCALE) as u32);
    let mut painter = CpuPainter::new(1);
    let _ = painter.fill_masks(&mut rt.text.atlas);
    let mut out = vec![0; (size.0 * size.1 * 4) as usize];
    let scene = Scene::new(
        &rt.instances,
        &rt.text.atlas,
        &rt.images,
        size,
        rt.clear_color(),
    );
    painter
        .paint(&scene, &mut Target::new(&mut out, size.0, size.1))
        .expect("the CPU painter draws the page");
    out
}

/// The box around the pixels that differ, `[x0, y0, x1, y1]` in points.
pub fn difference(a: &[u8], b: &[u8]) -> Option<[f32; 4]> {
    let row = (WIDTH * SCALE) as usize;
    let mut found: Option<[usize; 4]> = None;
    for (at, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        if p != q {
            let (x, y) = (at % row, at / row);
            let [x0, y0, x1, y1] = found.unwrap_or([x, y, x, y]);
            found = Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)]);
        }
    }
    found.map(|f| f.map(|v| v as f32 / SCALE))
}

pub fn ink(pixels: &[u8]) -> usize {
    pixels.chunks(4).filter(|p| *p != &pixels[..4]).count()
}

/// The ids of the mounted blocks, in the order drawn.
pub fn mounted(rt: &Runtime<Page>) -> Vec<u64> {
    rt.elements()
        .iter()
        .filter_map(|e| e.key.as_deref()?.strip_prefix("block-")?.parse().ok())
        .collect()
}

pub fn field_rect(rt: &Runtime<Page>, id: u64) -> [f32; 4] {
    let key = field_key(id);
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(&key))
        .expect("the field is mounted")
        .rect
}

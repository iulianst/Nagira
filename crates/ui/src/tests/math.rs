//! Headless tests of the formulas on the page of Read mode.

mod edit_mode;
mod fields;
mod ground;
mod loading;
mod look;
mod selection;
mod together;

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use rune::render::KIND_IMAGE;
use rune::{ElementInfo, Runtime, Waker};

use super::helpers::*;
use crate::changes::poll;
use crate::files::{Loaded, show_opened};
use crate::mode::Mode;
use crate::{State, is_settled, show_mode, view};

/// Beside the file panel, this leaves [`TEXT`] for the text.
const WINDOW: (f32, f32) = (900.0, 700.0);

/// The width of the text in a window as wide as [`WINDOW`].
const TEXT: f32 = 598.0;

/// No picture.
const NONE: [[f32; 4]; 0] = [];

/// How long a test waits for a formula.
const LONG: Duration = Duration::from_secs(20);

/// A frame at 120 Hz.
const FRAME: f64 = 1.0 / 120.0;

/// A window, and what tells that a formula has ended.
struct Page {
    rt: Runtime<State>,
    wakes: mpsc::Receiver<()>,
}

/// A window with `s`, in which nothing has arrived yet.
fn window(mut s: State) -> Page {
    let (woken, wakes) = mpsc::channel();
    let wake: Waker = Arc::new(move || {
        // A test that does not look any more has dropped the other end.
        let _ = woken.send(());
    });
    s.formulas.start(wake);
    let mut rt = Runtime::new(s, view, WINDOW, env());
    // Rune's own check builds the view after a scroll.
    rt.check_live_only(false);
    // Else what is painted in a scroll area has places in that area, not in the window.
    rt.set_spatial_nodes_enabled(false);
    settle(&mut rt);
    Page { rt, wakes }
}

/// A window with the document `markdown`, before its formulas are there.
fn shown(markdown: &str) -> Page {
    let mut s = State::new(Vec::new());
    s.show_loaded(loaded(markdown));
    window(s)
}

/// The page of `markdown` with all its formulas in view drawn.
fn drawn(markdown: &str) -> Page {
    let mut page = shown(markdown);
    page.wait();
    page
}

impl Page {
    /// Takes what comes next, without a frame. Returns whether the page has to be built again.
    fn take_next(&mut self) -> bool {
        self.wakes.recv_timeout(LONG).expect("a formula ends");
        self.poll()
    }

    /// Takes what has arrived, as the app does.
    fn poll(&mut self) -> bool {
        let mut is_changed = false;
        self.rt.update_if(|s, tx| {
            is_changed = poll(s, tx.clock(), tx);
            is_changed
        });
        is_changed
    }

    /// Lets all that the page asks for arrive.
    fn wait(&mut self) {
        while self.rt.state.formulas.is_asking() {
            self.take_next();
            settle(&mut self.rt);
        }
    }

    /// Lets the page come to rest. A formula that had no room is asked for again once there is some, and its picture can
    /// come at any time.
    fn rest(&mut self) {
        for _ in 0..20 {
            self.wait();
            let is_changed = self.poll();
            settle(&mut self.rt);
            if !is_changed && !self.rt.state.formulas.is_asking() {
                return;
            }
        }
        panic!("nothing runs while the app is idle");
    }

    /// Shows another document, as opening a file does.
    fn open(&mut self, markdown: &str) {
        let path = PathBuf::from("another.md");
        self.rt
            .update(|s, tx| show_opened(s, tx, path, loaded(markdown)));
        settle(&mut self.rt);
    }

    fn zoom_to(&mut self, steps: i32) {
        self.rt.update(|s, _| s.font_steps = steps);
        settle(&mut self.rt);
    }

    fn show(&mut self, mode: Mode) {
        self.rt.update(|s, tx| show_mode(s, tx, mode));
        settle(&mut self.rt);
    }

    /// Scrolls by so many points.
    fn scroll(&mut self, by: f32) {
        self.rt.wheel(500.0, 400.0, -by);
        settle(&mut self.rt);
    }

    /// The text that shows `content`.
    fn text(&self, content: &str) -> ElementInfo {
        let mut elements = self.rt.elements().into_iter();
        let found = elements.find(|e| e.text.as_deref() == Some(content));
        found.unwrap_or_else(|| panic!("no text element shows {content:?}"))
    }

    /// The places of the drawn formulas in the window, in the order in which they are painted. With the margins of the
    /// pictures.
    fn pictures(&self) -> Vec<[f32; 4]> {
        let scale = self.rt.env().scale;
        let painted = self.rt.instances().iter();
        let images = painted.filter(|instance| instance.params[1] == KIND_IMAGE);
        images
            .map(|image| image.rect.map(|side| side / scale))
            .collect()
    }

    /// The place of the only formula.
    fn picture(&self) -> [f32; 4] {
        let pictures = self.pictures();
        assert_eq!(pictures.len(), 1, "{pictures:?}");
        pictures[0]
    }
}

/// `content` as a document that is no file.
fn loaded(content: &str) -> Loaded {
    Loaded {
        items: nagira_render::reading_items(content),
        has_bom: false,
        text: content.to_owned(),
    }
}

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

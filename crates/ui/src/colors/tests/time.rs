//! Headless tests of the time that a frame has to read code. Without any, each frame reads one block.

use std::sync::atomic::{AtomicUsize, Ordering};

use rune::Tx;

use super::*;
use crate::changes::setup;
use crate::{io, is_settled};

/// How many frames a page may take to get its colors.
const MOST_FRAMES: usize = 100;

/// How many frames a page at rest is watched for.
const AT_REST: usize = 30;

/// Counts how often the app was woken since the count was last taken.
#[derive(Clone, Default)]
struct Wakes(Arc<AtomicUsize>);

impl Wakes {
    fn waker(&self) -> Waker {
        let count = Arc::clone(&self.0);
        Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn take(&self) -> usize {
        self.0.swap(0, Ordering::SeqCst)
    }
}

/// `n` different blocks of code, with a paragraph between them.
pub(super) fn blocks(n: usize) -> String {
    let line = |i, line| format!("let a{i}_{line} = {line};\n");
    let block = |i| {
        let lines: String = (0..6).map(|n| line(i, n)).collect();
        format!("```rust\n{lines}```\n\nText {i}.\n\n")
    };
    (0..n).map(block).collect()
}

/// The app where a frame has no time to read code.
pub(super) struct Slow {
    pub(super) rt: Runtime<State>,
    wakes: Wakes,
}

impl Slow {
    /// Shows the state, in one frame.
    pub(super) fn new(mut state: State) -> Self {
        let wakes = Wakes::default();
        state.colors.limit = Duration::ZERO;
        state.colors.start(wakes.waker());
        let mut rt = Runtime::new(state, view, (900.0, 500.0), env());
        rt.poll = Some(poll);
        rt.frame(FRAME);
        Self { rt, wakes }
    }

    /// How many blocks were read since the last call.
    pub(super) fn reads(&mut self) -> usize {
        self.rt.state.colors.reads.take()
    }

    /// How many built blocks have no colors yet.
    pub(super) fn plain(&self) -> usize {
        let built = built(&self.rt);
        built.iter().filter(|code| !is_kept(&self.rt, code)).count()
    }

    /// Runs frames for as long as the app is woken, then sees that all built blocks have their colors and that the app
    /// does nothing any more. Returns how many frames it took.
    pub(super) fn rest(&mut self) -> usize {
        self.reads();
        let mut count = 0;
        while self.wakes.take() > 0 {
            assert!(count < MOST_FRAMES, "the app wakes itself without end");
            self.rt.frame(FRAME);
            count += 1;
            let reads = self.reads();
            assert!(reads <= 1, "{reads} blocks were read in a frame");
        }
        frames(&mut self.rt, AT_REST);
        assert_eq!((self.reads(), self.wakes.take()), (0, 0));
        assert_eq!(self.plain(), 0);
        assert_eq!(self.rt.next_wake(), None);
        count
    }

    /// Runs frames after the code went away, in which nothing may be read.
    fn comes_to_nothing(&mut self) {
        self.reads();
        self.wakes.take();
        frames(&mut self.rt, FADED);
        assert_eq!((self.reads(), self.wakes.take()), (0, 0));
        assert_eq!(kept(&self.rt), 0);
        assert_eq!(self.rt.next_wake(), None);
    }

    /// Scrolls to a part of the document, and shows it in one frame.
    pub(super) fn jump(&mut self, part: f32) {
        let to = move |s: &mut State, tx: &mut Tx| tx.scroll_to_y("doc", s.scroll_max_y * part);
        self.rt.update(to);
        self.rt.frame(FRAME);
    }
}

#[test]
fn each_frame_reads_one_more_block() {
    let mut slow = Slow::new(state_of(&blocks(40)));
    assert_eq!(slow.reads(), 1);
    let plain = slow.plain();
    assert!(plain > 1, "{plain}");
    let frames = slow.rest();
    assert!((1..=plain).contains(&frames), "{frames} for {plain}");
}

#[test]
fn a_page_gets_its_colors_after_a_scroll() {
    let mut slow = Slow::new(state_of(&blocks(200)));
    for _ in 0..30 {
        slow.rt.wheel(400.0, 400.0, -600.0);
        slow.rt.frame(FRAME);
    }
    assert!(slow.plain() > 0);
    slow.rest();
    slow.jump(1.0);
    assert!(slow.plain() > 0);
    slow.rest();
}

#[test]
fn a_page_gets_its_colors_with_both_ends_of_a_selection_away() {
    let mut slow = Slow::new(state_of(&blocks(60)));
    slow.rt.key(primary('a'));
    slow.rt.frame(FRAME);
    slow.jump(0.5);
    assert!(slow.plain() > 0);
    slow.rest();
    slow.rt.update(|_, _| {});
    slow.rt.frame(FRAME);
    slow.rest();
}

#[test]
fn a_page_gets_its_colors_after_a_copy() {
    for is_at_rest in [true, false] {
        let mut slow = Slow::new(state_of(&blocks(60)));
        let board = rune::clipboard::memory();
        slow.rt.use_clipboard(&board);
        slow.rt.key(primary('a'));
        slow.rt.frame(FRAME);
        if is_at_rest {
            slow.rest();
        }
        // The copy builds all rows of the selection, those of the page that are still plain included.
        slow.rt.key(primary('c'));
        slow.rt.frame(FRAME);
        assert_eq!(slow.plain() == 0, is_at_rest);
        let copied = board.content().expect("a copy");
        assert!(copied.text().contains("let a59_5 = 5;"));
        // A copy at rest costs one frame more, since the app was woken for its rows.
        let frames = slow.rest();
        assert!(frames == 1 || !is_at_rest, "{frames}");
    }
}

#[test]
fn what_was_left_does_not_matter_later() {
    let left = || {
        let slow = Slow::new(opened(&blocks(40)));
        assert!(slow.plain() > 0);
        slow
    };
    let mut slow = left();
    slow.rt.update(|s, tx| set_mode(s, tx, Mode::Source));
    slow.comes_to_nothing();

    let mut slow = left();
    slow.rt.update(|s, tx| close_file(s, tx, 0));
    slow.comes_to_nothing();

    let mut slow = left();
    slow.rt.update(|s, _| s.show_loaded(loaded("No code.\n")));
    slow.comes_to_nothing();

    let other = blocks(30).replace("let a", "let ab");
    let mut slow = left();
    slow.rt.update(|s, _| s.show_loaded(loaded(&other)));
    slow.rt.frame(FRAME);
    slow.rest();

    let mut slow = left();
    let path = slow.rt.state.shown_path().expect("a file is shown");
    let done = io::look_with(path, loaded(&other));
    slow.rt.update(|s, tx| io::arrive(s, tx, done));
    slow.rt.frame(FRAME);
    slow.rest();
    assert!(
        built(&slow.rt)
            .iter()
            .all(|code| code.starts_with("let ab"))
    );
}

#[test]
fn a_theme_does_not_start_it_again() {
    let mut slow = Slow::new(state_of(&blocks(40)));
    slow.rest();
    slow.rt.set_system_dark(true);
    frames(&mut slow.rt, AT_REST);
    assert_eq!((slow.reads(), slow.wakes.take()), (0, 0));
    let keyword = code_color(CodeKind::Keyword, &theme(true));
    assert_eq!(ink(&mut slow.rt, "let"), keyword);
}

/// Three different blocks.
fn three() -> [Code; 3] {
    let rust = Language::of_info("rust").expect("a language");
    ["let a;", "let b;", "let c;"].map(|text| Code::of_text(rust, text).expect("code"))
}

#[test]
fn the_time_adds_up() {
    let [a, b, c] = three();
    let wakes = Wakes::default();
    let mut colors = Colors {
        limit: Duration::ZERO,
        ..Colors::default()
    };
    colors.start(wakes.waker());
    assert!(colors.get(&a).is_some());
    assert_eq!(wakes.take(), 0);
    assert!(colors.get(&b).is_none());
    assert_eq!(wakes.take(), 1);
    assert!(colors.get(&c).is_none());
    assert!(colors.get(&a).is_some(), "what is kept takes no time");
    assert_eq!(wakes.take(), 0);
    assert!(colors.next_frame());
    assert!(colors.get(&b).is_some());
    assert!(!colors.next_frame());

    let mut colors = Colors::default();
    assert!([a, b, c].iter().all(|code| colors.get(code).is_some()));
    assert!(!colors.next_frame());
}

#[test]
fn the_app_is_woken_from_its_start_on() {
    let wakes = Wakes::default();
    let mut s = State::default();
    s.colors.limit = Duration::ZERO;
    setup(&mut s, wakes.waker());
    for code in three() {
        s.colors.get(&code);
    }
    assert_eq!(wakes.take(), 1);
}

#[test]
fn code_that_is_left_is_not_settled() {
    let mut slow = Slow::new(state_of(&blocks(3)));
    assert!(!is_settled(&slow.rt.state));
    slow.rest();
    assert!(is_settled(&slow.rt.state));
}

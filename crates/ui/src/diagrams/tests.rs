use std::cell::Ref;
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread::{self, ThreadId};

use nagira_markdown::parse;
use rune::Runtime;

use super::*;
use crate::changes::{poll, setup};
use crate::files::{Loaded, close_file};
use crate::mode::Mode;
use crate::picker::picked;
use crate::tests::helpers::{env, fixture, opened, second, settle, state_of};
use crate::{State, show_mode, view};

mod with_caret;

/// A diagram that ends in a panic in the dark theme.
const BROKEN: &str = "broken";

const LIGHT: Look = Look {
    dark: false,
    narrow: false,
};

const DARK: Look = Look {
    dark: true,
    ..LIGHT
};

/// The size of every drawing, and its SVG.
const SIZE: [f32; 2] = [100.0, 50.0];
const SVG: &str = r#"<svg width="100" height="50"></svg>"#;

/// Diagrams whose drawings have the most lines of text of one that is not very large, and one line more.
const SMALLER: &str = "smaller";
const LARGE: &str = "large";
const TEXT: &str =
    r##"<text x="1" y="9" fill="#102030" font-family="serif" font-size="13">a</text>"##;

/// How long a test waits for what has to come.
const LONG: Duration = Duration::from_secs(20);

/// The limit where a diagram has to run into it.
const SHORT: Duration = Duration::from_millis(250);

/// Diagrams whose drawings wait until the test lets them go.
struct Trial {
    diagrams: Diagrams,
    /// The threads that drew.
    threads: Arc<Mutex<HashSet<ThreadId>>>,
    signals: Signals,
}

struct Signals {
    /// The diagrams that have begun.
    begun: mpsc::Receiver<(Arc<str>, Look)>,
    /// Lets one diagram go for each signal, and all when it is dropped.
    gate: mpsc::Sender<()>,
    wakes: mpsc::Receiver<()>,
}

fn trial(limit: Duration) -> Trial {
    let (woken, wakes) = mpsc::channel();
    let wake: Waker = Arc::new(move || {
        // A test that does not look any more has dropped the other end.
        let _ = woken.send(());
    });
    let (starts, begun) = mpsc::channel();
    let (gate, opened) = mpsc::channel();
    let opened = Mutex::new(opened);
    let threads = Arc::new(Mutex::new(HashSet::new()));
    let seen = threads.clone();
    let work = move |code: &Arc<str>, look: &Look| {
        seen.lock()
            .expect("no panic here")
            .insert(thread::current().id());
        let _ = starts.send((code.clone(), *look));
        assert!(**code != *BROKEN || !look.dark, "as the test wants it");
        let _ = opened.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let mut picture = picture::read(&svg_of(code))?;
        picture.unknown = code.matches("??").count();
        Ok(picture)
    };
    let mut diagrams = Diagrams::default();
    diagrams.start(wake.clone());
    let work = Arc::new(work);
    let worker = |settings| {
        let work = work.clone();
        let work = move |code: &Arc<str>, look: &Look| work(code, look);
        let settings = Settings { limit, ..settings };
        OnceCell::from(Worker::new(settings, wake.clone(), Box::new(work)))
    };
    diagrams.worker = worker(WORK);
    diagrams.own.get_mut().worker = worker(super::own::OWN_WORK);
    Trial {
        diagrams,
        threads,
        signals: Signals { begun, gate, wakes },
    }
}

/// A drawing with no text, but for [`LARGE`] and [`SMALLER`].
fn svg_of(code: &str) -> String {
    let count = match code {
        SMALLER => 500,
        _ if code.starts_with(LARGE) => 501,
        _ => return SVG.to_owned(),
    };
    SVG.replace("</svg>", &format!("{}</svg>", TEXT.repeat(count)))
}

impl Signals {
    /// The code and the look of the next diagram that begins.
    fn begins(&self) -> (String, Look) {
        let (code, look) = self.begun.recv_timeout(LONG).expect("a diagram begins");
        (code.to_string(), look)
    }

    fn let_go(&self) {
        self.gate.send(()).expect("a diagram waits");
    }

    /// Waits until a diagram has ended.
    fn ends(&self) {
        self.wakes.recv_timeout(LONG).expect("a diagram ends");
    }
}

impl Trial {
    /// Builds a row with a diagram.
    fn get(&self, code: &str, look: Look) -> Shown {
        self.diagrams.row_built();
        self.diagrams.get(code, look)
    }

    /// Lets the next diagram go, and takes it.
    fn next(&mut self) -> bool {
        self.signals.let_go();
        self.signals.ends();
        self.diagrams.take_arrived(0.0)
    }

    /// Asks for `code`, and gives its drawing once it is there.
    fn drawn(&mut self, code: &str, look: Look) -> Arc<Picture> {
        self.get(code, look);
        assert_eq!(self.signals.begins(), (code.to_owned(), look));
        assert!(self.next());
        picture(&self.get(code, look))
    }

    fn worker(&self) -> &Worker<Arc<str>, Look, Picture, Failure> {
        self.diagrams.worker.get().expect("a worker")
    }

    fn waiting(&self) -> usize {
        self.worker().waiting()
    }

    /// Waits until all is done, and checks that nothing more has begun.
    fn nothing_else_begins(&self) {
        self.worker().wait_until_idle();
        assert!(self.signals.begun.try_recv().is_err());
    }
}

impl Diagrams {
    fn count(&self) -> usize {
        self.entries.borrow().len()
    }

    /// The code of each diagram that is kept.
    pub(crate) fn codes(&self) -> Vec<String> {
        let entries = self.entries.borrow();
        let mut codes: Vec<_> = entries.keys().map(ToString::to_string).collect();
        codes.sort();
        codes
    }

    pub(crate) fn has_entries(&self) -> bool {
        self.count() > 0
    }

    pub(crate) fn has_worker(&self) -> bool {
        self.worker.get().is_some()
    }

    /// Waits until the worker, which has to be there, has no thread.
    pub(crate) fn wait_until_idle(&self) {
        self.worker.get().expect("a worker").wait_until_idle();
    }

    /// Lets go of all drawings, as if their rows had been out of view for long.
    pub(crate) fn let_go(&mut self) {
        self.revision += 2;
        self.trim(0);
    }

    /// Makes all diagrams fail, as one that takes too long in another look does.
    pub(crate) fn fail(&mut self) {
        for entry in self.entries.get_mut().values_mut() {
            entry.drawing = Drawing::Failed(Failure::Other);
        }
        self.revision += 1;
    }
}

fn picture(shown: &Shown) -> Arc<Picture> {
    match shown {
        Shown::Picture(picture) => picture.clone(),
        _ => panic!("there is no drawing"),
    }
}

fn failure(shown: Shown) -> Option<Failure> {
    match shown {
        Shown::Failed(failure) => Some(failure),
        _ => None,
    }
}

fn is_working(shown: &Shown) -> bool {
    matches!(shown, Shown::Working)
}

/// A document with a diagram for each of `codes`.
fn document(codes: &[&str]) -> Loaded {
    let fences = codes
        .iter()
        .map(|code| format!("```mermaid\n{code}\n```\n"));
    let text: String = fences.collect();
    Loaded {
        items: nagira_render::items(&parse(&text)),
        has_bom: false,
        text,
    }
}

#[test]
fn a_diagram_is_drawn_once() {
    let mut t = trial(LONG);
    assert_eq!(t.diagrams.revision, 1);
    assert!(is_working(&t.get("a", LIGHT)));
    assert!(is_working(&t.get("a", LIGHT)));
    assert_eq!(t.signals.begins(), ("a".to_owned(), LIGHT));
    assert!(t.next());
    assert_eq!(t.diagrams.revision, 2);
    assert_eq!(picture(&t.get("a", LIGHT)).size, SIZE);
    assert!(!t.diagrams.take_arrived(0.0));
    t.nothing_else_begins();
}

#[test]
fn the_engine_draws_in_the_background() {
    let (woken, wakes) = mpsc::channel();
    let mut diagrams = Diagrams::default();
    diagrams.start(Arc::new(move || {
        let _ = woken.send(());
    }));
    let code = "graph LR\nA-->B";
    assert!(is_working(&diagrams.get(code, LIGHT)));
    wakes.recv_timeout(LONG).expect("the diagram ends");
    assert!(diagrams.take_arrived(0.0));
    assert!(picture(&diagrams.get(code, LIGHT)).size[0] > 0.0);
}

#[test]
fn the_old_drawing_stays_until_the_new_one() {
    let mut t = trial(LONG);
    let light = t.drawn("a", LIGHT);
    assert!(Arc::ptr_eq(&light, &picture(&t.get("a", DARK))));
    assert_eq!(t.signals.begins(), ("a".to_owned(), DARK));
    assert!(t.next());
    let dark = picture(&t.get("a", DARK));
    assert!(!Arc::ptr_eq(&light, &dark));

    t.get("a", LIGHT);
    t.signals.begins();
    t.get("a", DARK);
    assert!(!t.next(), "the light one is not asked for any more");
    assert!(Arc::ptr_eq(&dark, &picture(&t.get("a", DARK))));
    t.nothing_else_begins();
}

#[test]
fn a_failure_takes_the_place_of_the_old_drawing() {
    let mut t = trial(LONG);
    t.drawn(BROKEN, LIGHT);
    picture(&t.get(BROKEN, DARK));
    t.signals.begins();
    t.signals.ends();
    assert!(t.diagrams.take_arrived(0.0));
    assert_eq!(failure(t.get(BROKEN, DARK)), Some(Failure::Other));
    assert_eq!(failure(t.get(BROKEN, LIGHT)), Some(Failure::Other));
    t.nothing_else_begins();

    t.diagrams.clear();
    assert!(is_working(&t.get(BROKEN, LIGHT)));
    assert_eq!(t.signals.begins(), (BROKEN.to_owned(), LIGHT));
}

#[test]
fn another_document_drops_what_was_asked() {
    let mut t = trial(LONG);
    t.get("a", LIGHT);
    t.signals.begins();
    t.get("b", LIGHT);
    t.diagrams.clear();
    t.signals.let_go();
    t.nothing_else_begins();
    assert!(!t.diagrams.take_arrived(0.0));
    assert_eq!(t.diagrams.entries.borrow().capacity(), 0);
}

#[test]
fn only_the_code_that_is_left_is_kept() {
    let mut t = trial(LONG);
    let first = t.drawn("a", LIGHT);
    t.drawn("b", LIGHT);
    t.get("c", LIGHT);
    t.signals.begins();
    t.get("d", LIGHT);
    t.diagrams.keep(["a"].into_iter());
    assert_eq!((t.diagrams.count(), t.waiting()), (1, 0));
    assert!(!t.next(), "nothing has the code any more");
    assert!(Arc::ptr_eq(&first, &picture(&t.get("a", LIGHT))));
}

#[test]
fn diagrams_that_were_scrolled_past_are_dropped() {
    let mut t = trial(LONG);
    t.get("under way", LIGHT);
    t.signals.begins();
    for index in 0..50 {
        t.get(&index.to_string(), LIGHT);
    }
    for waiting in [49, 48, 1] {
        t.signals.let_go();
        t.signals.ends();
        // Once the next one has begun, it does not wait any more.
        t.signals.begins();
        assert!(t.diagrams.take_arrived(0.0));
        assert_eq!(t.waiting(), waiting);
        assert!(is_working(&t.get("0", LIGHT)));
    }
    assert!(is_working(&t.get("1", LIGHT)));
    assert_eq!(t.waiting(), 2);
}

#[test]
fn diagrams_that_were_scrolled_past_are_dropped_without_one_in_view() {
    let mut t = trial(LONG);
    t.get("under way", LIGHT);
    t.signals.begins();
    for index in 0..50 {
        t.get(&index.to_string(), LIGHT);
    }
    for waiting in [49, 48, 0] {
        t.signals.let_go();
        t.signals.ends();
        t.signals.begins();
        assert!(t.diagrams.take_arrived(0.0));
        assert_eq!(t.waiting(), waiting);
        // The rows in view have no diagram.
        t.diagrams.row_built();
    }
}

#[test]
fn every_row_of_the_page_says_that_it_is_built() {
    let mut s = state_of("no diagram");
    s.diagrams.revision = 5;
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    settle(&mut rt);
    assert_eq!(rt.state.diagrams.built.get(), 5);
    rt.update(|s, _| s.diagrams.revision = 6);
    settle(&mut rt);
    assert_eq!(rt.state.diagrams.built.get(), 6);
}

#[test]
fn diagrams_in_view_are_drawn_while_no_row_is_built() {
    let mut t = trial(LONG);
    let codes = ["a", "b", "c", "d", "e", "f"];
    for code in codes {
        t.get(code, LIGHT);
    }
    // A hidden window takes what arrives, and builds its rows when it is back.
    for _ in codes {
        t.signals.begins();
        assert!(t.next());
    }
    t.diagrams.trim(0);
    for code in codes {
        picture(&t.get(code, LIGHT));
    }
    t.nothing_else_begins();
}

#[test]
fn another_mode_drops_what_waits() {
    let mut t = trial(LONG);
    t.get("a", LIGHT);
    t.signals.begins();
    t.get("b", LIGHT);
    t.diagrams.drop_waiting();
    assert_eq!(t.waiting(), 0);
    assert!(is_working(&t.get("b", LIGHT)));
    assert_eq!(t.waiting(), 1);
    assert!(t.next());
    picture(&t.get("a", LIGHT));
}

#[test]
fn a_slow_diagram_fails_for_every_look() {
    let mut t = trial(SHORT);
    t.get("a", LIGHT);
    t.signals.begins();
    t.get("a", DARK);
    t.signals.ends();
    assert!(t.diagrams.take_arrived(0.0));
    assert_eq!(failure(t.get("a", LIGHT)), Some(Failure::TooLarge));
    assert_eq!(failure(t.get("a", DARK)), Some(Failure::TooLarge));
    t.signals.let_go();
    t.nothing_else_begins();
}

#[test]
fn a_failure_that_was_not_taken_yet_drops_the_other_look() {
    let mut t = trial(LONG);
    t.get("a", LIGHT);
    t.signals.begins();
    t.get("c", LIGHT);
    t.get(BROKEN, DARK);
    t.signals.let_go();
    // The broken one ends by itself, and `c` is under way.
    for code in [BROKEN, "c"] {
        assert_eq!(t.signals.begins().0, code);
        t.signals.ends();
    }
    t.get(BROKEN, LIGHT);
    assert_eq!(t.waiting(), 1);
    assert!(t.diagrams.take_arrived(0.0));
    assert_eq!(t.waiting(), 0);
    assert_eq!(failure(t.get(BROKEN, LIGHT)), Some(Failure::Other));
}

#[test]
fn a_panic_leaves_the_code() {
    let mut t = trial(LONG);
    assert!(is_working(&t.get(BROKEN, DARK)));
    t.signals.ends();
    assert!(t.diagrams.take_arrived(0.0));
    assert_eq!(failure(t.get(BROKEN, DARK)), Some(Failure::Other));
}

#[test]
fn only_the_last_look_waits() {
    let mut t = trial(LONG);
    t.get("a", LIGHT);
    t.signals.begins();
    t.get("b", LIGHT);
    t.get("b", DARK);
    assert_eq!(t.waiting(), 1);
    assert!(t.next());
    assert_eq!(t.signals.begins(), ("b".to_owned(), DARK));
}

#[test]
fn going_back_to_the_old_look_drops_the_new_one() {
    let mut t = trial(LONG);
    let light = t.drawn("a", LIGHT);
    t.get("under way", LIGHT);
    t.signals.begins();
    t.get("a", DARK);
    assert_eq!(t.waiting(), 1);
    assert!(Arc::ptr_eq(&light, &picture(&t.get("a", LIGHT))));
    assert_eq!(t.waiting(), 0);
    assert!(t.next());
    t.nothing_else_begins();
}

#[test]
fn drawings_out_of_view_go_first() {
    let mut t = trial(LONG);
    for code in ["a", "b", "c"] {
        t.drawn(code, LIGHT);
    }
    for (code, revision) in [("a", 1), ("b", 2), ("c", 5)] {
        t.diagrams.revision = revision;
        t.get(code, LIGHT);
    }
    let is_dropped = |t: &Trial, code: &str| {
        let entries = t.diagrams.entries.borrow();
        matches!(entries[code].drawing, Drawing::Dropped(SIZE, 0))
    };
    t.diagrams.trim(2 * SVG.len());
    assert!(is_dropped(&t, "a") && !is_dropped(&t, "b"));
    t.diagrams.trim(0);
    assert!(is_dropped(&t, "b"));
    picture(&t.get("c", LIGHT));
    for code in ["a", "b"] {
        assert!(matches!(t.get(code, LIGHT), Shown::Room(SIZE, 0)));
        assert_eq!(t.signals.begins(), (code.to_owned(), LIGHT));
        assert!(t.next());
        picture(&t.get(code, LIGHT));
    }
}

#[test]
fn a_text_that_is_too_large_is_not_kept() {
    let mut diagrams = Diagrams::default();
    diagrams.start(Arc::new(|| {}));
    let shown = diagrams.get(&"%".repeat(40_000), LIGHT);
    assert_eq!(failure(shown), Some(Failure::TooLarge));
    assert_eq!(diagrams.count(), 0);
}

#[test]
fn without_a_diagram_there_is_no_worker() {
    let mut diagrams = Diagrams::default();
    assert!(is_working(&diagrams.get("a", LIGHT)));
    assert_eq!(diagrams.count(), 0);
    diagrams.start(Arc::new(|| {}));
    assert!(!diagrams.take_arrived(0.0));
    diagrams.keep(["a"].into_iter());
    diagrams.drop_waiting();
    diagrams.clear();
    assert!(diagrams.worker.get().is_none());
}

#[test]
fn the_app_keeps_the_diagrams_of_its_document() {
    let Trial {
        diagrams, signals, ..
    } = trial(LONG);
    let mut s = State::default();
    setup(&mut s, Arc::new(|| {}));
    assert_eq!(s.diagrams.revision, 1);
    s.diagrams = diagrams;
    s.show_loaded(document(&["a", "b"]));
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    rt.state.diagrams.get("a", LIGHT);
    signals.begins();
    rt.state.diagrams.get("b", LIGHT);
    signals.let_go();
    signals.ends();
    rt.update(|s, tx| assert!(poll(s, 0.0, tx)));
    picture(&rt.state.diagrams.get("a", LIGHT));

    signals.begins();
    rt.state.diagrams.get("c", LIGHT);
    rt.update(|s, _| s.reload_shown(document(&["a", "c"])));
    assert_eq!(rt.state.diagrams.count(), 2);
    rt.update(|s, tx| show_mode(s, tx, Mode::Source));
    let worker = rt.state.diagrams.worker.get().expect("a worker");
    assert_eq!(worker.waiting(), 0);
    rt.update(|s, _| s.reload_shown(document(&["a"])));
    assert_eq!(rt.state.diagrams.count(), 2, "for the way back");
    rt.update(|s, tx| show_mode(s, tx, Mode::Read));
    assert_eq!(rt.state.diagrams.count(), 1);
}

#[test]
fn another_document_takes_the_diagrams_away() {
    let mut s = opened(&fixture());
    s.diagrams = trial(LONG).diagrams;
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    settle(&mut rt);
    let ask = |rt: &Runtime<State>| {
        rt.state.diagrams.get("a", LIGHT);
        assert_eq!(rt.state.diagrams.count(), 1);
    };
    ask(&rt);
    rt.drop_files(vec![second()], Some((400.0, 300.0)));
    settle(&mut rt);
    assert_eq!(rt.state.shown_path(), Some(second().as_path()));
    assert_eq!(rt.state.diagrams.count(), 0);
    rt.update(|s, tx| close_file(s, tx, 0));
    ask(&rt);
    rt.update(|s, tx| close_file(s, tx, 0));
    assert_eq!(rt.state.diagrams.count(), 0);
    ask(&rt);
    rt.update(|s, tx| {
        let number = s.request.look_up();
        picked(s, tx, number, "b.md".to_owned(), Ok(document(&["b"])));
    });
    assert_eq!(rt.state.diagrams.count(), 0);
}

#[test]
fn a_scaled_text_keeps_the_letter_spacing_of_its_own_size() {
    for font in [text_font(false), text_font(true)] {
        let small = scaled(font, 0.6);
        assert_eq!(small.size, font.size * 0.6);
        assert_eq!(small.optical_size, rune::OpticalSize::Fixed(font.size));
    }
}

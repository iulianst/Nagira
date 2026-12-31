use std::sync::atomic::AtomicUsize;
use std::sync::{Mutex, PoisonError, mpsc};

use rune::Color;

use super::*;

mod real;
mod rest;
mod room;
mod undecoded;

/// A formula that cannot be drawn.
const BROKEN: &str = "broken";

/// How long a test waits for what has to come.
const LONG: Duration = Duration::from_secs(20);

const DARK: [u8; 3] = [0; 3];
const LIGHT: [u8; 3] = [255; 3];

/// Formulas whose drawings wait until the test lets them go. The `em` of a look is the size of its picture in MiB.
struct Trial {
    formulas: Formulas,
    /// The formulas that have begun, with their MiB.
    begun: mpsc::Receiver<(String, usize)>,
    /// Lets one formula go for each signal, and all when it is dropped.
    gate: mpsc::Sender<()>,
    /// Told for each formula that has ended.
    ended: mpsc::Receiver<()>,
    /// Told each time the cache itself wakes the app.
    wakes: mpsc::Receiver<()>,
    /// The bytes of the pictures that wait to be taken.
    untaken: Arc<AtomicUsize>,
}

fn look_in(mib: usize, ink: [u8; 3]) -> Look {
    let em = (mib as f32).to_bits();
    Look { em, ink }
}

fn look(mib: usize) -> Look {
    look_in(mib, DARK)
}

fn mib_of(look: Look) -> usize {
    f32::from_bits(look.em) as usize
}

/// Text of this size that is in no quote.
fn plain(size: f32) -> Around {
    Around {
        size,
        is_quoted: false,
    }
}

/// The formula `tex` in a paragraph.
fn key(tex: &str) -> Key {
    Key::new(tex, false, plain(15.0), false)
}

fn waker() -> (Waker, mpsc::Receiver<()>) {
    let (woken, wakes) = mpsc::channel();
    let wake = move || {
        // A test that does not look any more has dropped the other end.
        let _ = woken.send(());
    };
    (Arc::new(wake), wakes)
}

fn trial() -> Trial {
    trial_with(ImageCache::new(Arc::new(|| {})).rgba(1, 1, vec![255; 4]))
}

/// Each picture is `image`, whatever memory it is said to take.
fn trial_with(image: Image) -> Trial {
    let (starts, begun) = mpsc::channel();
    let (gate, opened) = mpsc::channel();
    let opened = Mutex::new(opened);
    let untaken = Arc::<AtomicUsize>::default();
    let counted = untaken.clone();
    let work = move |tex: &Tex, (_, look): &(Place, Look)| {
        let mib = mib_of(*look);
        let _ = starts.send((tex.source.to_string(), mib));
        let _ = opened.lock().unwrap_or_else(PoisonError::into_inner).recv();
        if &*tex.source == BROKEN {
            return Err(Failure::Refused);
        }
        let size = Size {
            width: 1.0,
            ascent: 1.0,
            descent: 0.0,
        };
        let bytes = mib * MIB;
        Sent::new(&counted, bytes, || {
            Ok(Drawn {
                image: image.clone(),
                size,
                places: None,
                bytes,
            })
        })
    };
    let (wake, wakes) = waker();
    let (end, ended) = waker();
    let mut formulas = Formulas::default();
    formulas.start(wake);
    let settings = Settings {
        limit: LONG,
        ..WORK
    };
    formulas.worker = OnceCell::from(Worker::new(settings, end, Box::new(work)));
    Trial {
        formulas,
        begun,
        gate,
        ended,
        wakes,
        untaken,
    }
}

/// How many MiB the picture has that is shown.
fn mib(shown: &Shown) -> Option<usize> {
    match shown {
        Shown::Drawn(drawn) => Some(drawn.bytes / MIB),
        Shown::NoRoom | Shown::Waiting => None,
        Shown::Failed => panic!("it cannot be drawn"),
    }
}

impl Trial {
    /// Builds a row with the formula `tex`, whose picture is to have `mib` MiB. Returns the MiB of the one shown.
    fn get(&self, tex: &str, size: usize) -> Option<usize> {
        mib(&self.formulas.get(&key(tex), look(size)))
    }

    /// Builds the page with these formulas, and returns the MiB of the pictures that are shown.
    fn page(&self, formulas: &[(&str, usize)]) -> Vec<Option<usize>> {
        self.formulas.page_is_built();
        let shown = formulas.iter().map(|(tex, size)| self.get(tex, *size));
        shown.collect()
    }

    /// The next formula that begins.
    fn begins(&self) -> (String, usize) {
        self.begun.recv_timeout(LONG).expect("a formula begins")
    }

    /// Lets a formula go, and waits until it has ended.
    fn ends(&self) {
        self.gate.send(()).expect("a formula waits");
        self.ended.recv_timeout(LONG).expect("a formula ends");
    }

    /// Lets a formula go, and takes it.
    fn next(&mut self) -> bool {
        self.ends();
        self.formulas.take_arrived()
    }

    /// Builds the page with `formulas`, now and as often as the cache wants it, and lets all go that is asked for.
    /// Returns how many were drawn.
    fn settle(&mut self, formulas: &[(&str, usize)]) -> usize {
        self.settle_with(|t| {
            t.formulas.page_is_built();
            for (tex, size) in formulas {
                t.formulas.get(&key(tex), look(*size));
            }
        })
    }

    fn settle_with(&mut self, build: impl Fn(&Self)) -> usize {
        let mut drawn = 0;
        build(self);
        for _ in 0..1_000 {
            let is_asking = self.is_asking();
            if !is_asking && !self.is_woken() {
                assert!(!self.formulas.take_arrived(), "nothing wakes the app");
                return drawn;
            }
            if is_asking {
                self.ends();
                drawn += 1;
            }
            if self.formulas.take_arrived() {
                build(self);
            }
        }
        panic!("it does not come to rest");
    }

    /// Whether the cache has woken the app since the last time.
    fn is_woken(&self) -> bool {
        self.wakes.try_iter().count() > 0
    }

    fn is_asking(&self) -> bool {
        self.formulas.is_asking()
    }

    fn worker(&self) -> &Drawer {
        self.formulas.worker.get().expect("a worker")
    }

    fn waiting(&self) -> usize {
        self.worker().waiting()
    }

    fn has(&self, tex: &str) -> bool {
        self.formulas.entries.borrow().contains_key(&key(tex))
    }

    /// The MiB of all pictures that are kept.
    fn kept(&self) -> usize {
        let entries = self.formulas.entries.borrow();
        entries.values().map(Entry::bytes).sum::<usize>() / MIB
    }

    /// Waits until all is done, and checks that nothing more has begun.
    fn nothing_else_begins(&self) {
        self.worker().wait_until_idle();
        assert!(self.begun.try_recv().is_err());
    }
}

#[test]
fn a_formula_is_drawn_once() {
    let mut t = trial();
    assert_eq!(t.formulas.revision, 1);
    assert_eq!(t.page(&[("a", 1), ("a", 1)]), [None, None]);
    assert_eq!(t.begins(), ("a".to_owned(), 1));
    assert!(t.next());
    assert_eq!(t.formulas.revision, 2);
    assert_eq!(t.page(&[("a", 1)]), [Some(1)]);
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.formulas.revision, 2);
    t.nothing_else_begins();
    assert!(!t.is_woken());
}

#[test]
fn without_a_formula_there_is_no_worker() {
    let mut formulas = Formulas::default();
    let shown = formulas.get(&key("a"), look(1));
    assert!(matches!(shown, Shown::Waiting), "before the start");
    let (wake, wakes) = waker();
    formulas.start(wake);
    formulas.page_is_built();
    assert!(!formulas.take_arrived());
    formulas.keep([("a", false)]);
    formulas.drop_waiting();
    formulas.clear();
    assert!(formulas.worker.get().is_none());
    assert!(formulas.entries.borrow().is_empty());
    assert!(wakes.try_recv().is_err());
}

#[test]
fn the_old_picture_stays_until_the_new_one() {
    let mut t = trial();
    t.settle(&[("a", 1)]);
    assert_eq!(t.page(&[("a", 2)]), [Some(1)]);
    assert!(t.next());
    assert_eq!(t.page(&[("a", 2)]), [Some(2)]);
}

#[test]
fn going_back_to_the_old_look_drops_the_new_one() {
    let mut t = trial();
    t.settle(&[("a", 1), ("b", 1)]);
    t.page(&[("a", 1), ("b", 1), ("under way", 1)]);
    while t.begins().0 != "under way" {}
    t.page(&[("a", 2), ("b", 2), ("under way", 1)]);
    assert_eq!(t.waiting(), 2);
    assert!(!t.is_woken());
    let all = [("a", 1), ("b", 1), ("under way", 1)];
    assert_eq!(t.page(&all), [Some(1), Some(1), None]);
    assert_eq!(t.wakes.try_iter().count(), 1, "one wake is enough");
    let revision = t.formulas.revision;
    assert!(!t.formulas.take_arrived());
    assert_eq!((t.waiting(), t.formulas.revision), (0, revision));
    assert!(t.next());
    t.nothing_else_begins();
}

#[test]
fn a_picture_that_is_not_wanted_any_more_is_not_taken() {
    let mut t = trial();
    t.settle(&[("a", 1)]);
    t.begins();
    t.page(&[("a", 2)]);
    assert_eq!(t.begins(), ("a".to_owned(), 2));
    t.page(&[("a", 1)]);
    let revision = t.formulas.revision;
    assert!(!t.next(), "no row shows it");
    assert_eq!(t.formulas.revision, revision);
    assert_eq!(t.page(&[("a", 1)]), [Some(1)]);
    t.nothing_else_begins();
}

#[test]
fn only_the_last_step_of_a_zoom_is_drawn() {
    let mut t = trial();
    t.page(&[("a", 1)]);
    t.begins();
    for size in 2..=21 {
        t.page(&[("a", size)]);
        // The app is woken, and takes the step before off.
        assert!(!t.formulas.take_arrived());
        assert_eq!(t.waiting(), 1);
    }
    t.next();
    assert_eq!(t.begins(), ("a".to_owned(), 21));
    assert!(t.next());
    assert_eq!(t.page(&[("a", 21)]), [Some(21)]);
    t.nothing_else_begins();
}

#[test]
fn each_place_has_a_picture_of_its_own() {
    let mut t = trial();
    let quoted = Around {
        is_quoted: true,
        ..plain(15.0)
    };
    let places = [
        (Key::new("a", false, plain(15.0), false), look(1)),
        (Key::new("a", false, plain(30.0), false), look(2)),
        (Key::new("a", false, plain(15.0), true), look_in(3, LIGHT)),
        (Key::new("a", true, plain(15.0), false), look(4)),
        (Key::new("a", false, quoted, false), look_in(5, LIGHT)),
    ];
    let page = |t: &Trial| {
        t.formulas.page_is_built();
        let shown = places
            .iter()
            .map(|(key, look)| mib(&t.formulas.get(&key.clone(), *look)));
        shown.collect::<Vec<_>>()
    };
    let drawn = t.settle_with(|t| {
        page(t);
    });
    assert_eq!(drawn, 5);
    assert_eq!(page(&t), [Some(1), Some(2), Some(3), Some(4), Some(5)]);
    assert!(!t.is_asking());
}

#[test]
fn a_formula_that_cannot_be_drawn_is_tried_once() {
    let mut t = trial();
    let is_failed = |t: &Trial, key: Key, look: Look| {
        t.formulas.page_is_built();
        matches!(t.formulas.get(&key, look), Shown::Failed)
    };
    assert!(!is_failed(&t, key(BROKEN), look(1)));
    assert!(t.next());
    assert_eq!(t.formulas.revision, 2);
    assert!(is_failed(&t, key(BROKEN), look(1)));
    assert!(is_failed(&t, key(BROKEN), look_in(2, LIGHT)));
    let in_link = Key::new(BROKEN, false, plain(30.0), true);
    assert!(is_failed(&t, in_link, look(1)));
    assert!(!t.has(BROKEN));

    t.formulas.keep([("a", false), (BROKEN, false)]);
    assert!(is_failed(&t, key(BROKEN), look(1)));
    t.begins();
    t.nothing_else_begins();
    t.formulas.keep([("a", false), (BROKEN, true)]);
    assert!(!is_failed(&t, key(BROKEN), look(1)), "it is another one");
    assert_eq!(t.begins().0, BROKEN);
}

#[test]
fn a_failure_takes_the_other_places_with_it() {
    let mut t = trial();
    t.formulas.page_is_built();
    t.get(BROKEN, 1);
    t.begins();
    let heading = Key::new(BROKEN, false, plain(30.0), false);
    t.formulas.get(&heading, look(2));
    t.ends();
    // Asked for after the end, but before it is taken.
    let in_link = Key::new(BROKEN, false, plain(15.0), true);
    t.formulas.get(&in_link, look(3));
    assert!(t.formulas.take_arrived());
    assert!(t.formulas.entries.borrow().is_empty());
    assert_eq!(t.waiting(), 0);
}

#[test]
fn a_failure_far_away_builds_nothing() {
    let mut t = trial();
    t.page(&[(BROKEN, 1)]);
    t.begins();
    t.page(&[]);
    assert!(!t.next());
    assert_eq!(t.formulas.revision, 1);
    t.formulas.page_is_built();
    assert!(matches!(
        t.formulas.get(&key(BROKEN), look(1)),
        Shown::Failed
    ));
}

#[test]
fn formulas_that_were_scrolled_past_are_dropped() {
    let mut t = trial();
    t.page(&[("under way", 1)]);
    t.begins();
    t.page(&[("under way", 1), ("a", 1), ("b", 1)]);
    t.page(&[("c", 1)]);
    assert_eq!(t.waiting(), 3);
    assert!(!t.next(), "no row shows it");
    assert_eq!(t.begins().0, "c");
    assert_eq!(t.waiting(), 0);
    assert!(!t.has("a") && !t.has("b"));
    assert_eq!(t.page(&[("a", 1), ("c", 1)]), [None, None]);
    assert_eq!(t.waiting(), 1);
}

#[test]
fn a_scroll_only_asks_for_the_new_rows() {
    let mut t = trial();
    t.page(&[("a", 1)]);
    t.get("b", 1);
    t.next();
    t.next();
    // Both are near, although the page was built with one of them.
    assert_eq!((t.get("a", 1), t.get("b", 1)), (Some(1), Some(1)));
}

#[test]
fn what_was_used_last_is_kept() {
    let mut t = trial();
    t.settle(&[("a", 15)]);
    t.settle(&[("b", 15)]);
    t.settle(&[("c", 1)]);
    assert!(t.has("a") && t.has("b"), "there is room for all");
    t.settle(&[("a", 15), ("c", 1)]);
    t.settle(&[("c", 1), ("d", 10)]);
    assert!(t.has("a") && !t.has("b"));
    assert_eq!(t.kept(), 26);
}

#[test]
fn arrivals_let_go_of_nothing_in_view() {
    let mut t = trial();
    t.page(&[("a", 30), ("b", 30), ("c", 30)]);
    // A hidden window takes what arrives, and builds its rows when it is back.
    for _ in 0..3 {
        assert!(t.next());
    }
    let all = [("a", 30), ("b", 30), ("c", 30)];
    assert_eq!(t.page(&all), [Some(30); 3]);
    assert_eq!(t.settle(&all), 0);
}

#[test]
fn another_document_takes_everything_away() {
    let mut t = trial();
    t.settle(&[("a", 1), (BROKEN, 1)]);
    while t.begun.try_recv().is_ok() {}
    t.page(&[("a", 1), ("b", 1)]);
    t.begins();
    t.page(&[("a", 1), ("b", 1), ("c", 1)]);
    t.formulas.clear();
    t.ends();
    t.nothing_else_begins();
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.formulas.entries.borrow().capacity(), 0);
    assert_eq!(t.formulas.failed.capacity(), 0);
}

#[test]
fn the_last_drawing_of_the_open_formula_follows_the_look() {
    let mut t = trial();
    let id = BlockId::default();
    t.settle(&[("a", 1)]);
    t.formulas.follow(Some((id, key("a"))));
    t.formulas.follow(Some((id, key(BROKEN))));
    t.settle(&[(BROKEN, 1)]);
    assert!(t.formulas.has_own_failed());
    assert_eq!(t.page(&[(BROKEN, 1)]), [Some(1)]);
    let light = look_in(2, LIGHT);
    t.settle_with(|t| {
        t.formulas.page_is_built();
        t.formulas.get(&key(BROKEN), light);
    });
    assert_eq!(mib(&t.formulas.get(&key(BROKEN), light)), Some(2));
    assert_eq!(mib(&t.formulas.there(&key(BROKEN))), Some(2));
}

#[test]
fn a_failure_of_the_open_formula_counts_at_another_place() {
    let mut t = trial();
    let id = BlockId::default();
    let heading = Key::new(BROKEN, false, plain(30.0), false);
    t.formulas.follow(Some((id, heading.clone())));
    t.formulas.page_is_built();
    t.formulas.get(&heading, look(1));
    t.begins();
    t.formulas.get(&key(BROKEN), look(1));
    t.formulas.follow(Some((id, key("a"))));
    assert!(t.next());
    let shown = t.formulas.get(&key(BROKEN), look(1));
    assert!(matches!(shown, Shown::Failed));
    t.nothing_else_begins();
}

/// What the tests of the page look at.
impl Formulas {
    /// The formulas that were asked for and are still known, in order, each with the ink of its picture.
    pub(crate) fn known(&self) -> Vec<(String, Option<[u8; 3]>)> {
        let entries = self.entries.borrow();
        let known = entries.iter().map(|(key, entry)| {
            let ink = match entry.drawing {
                Drawing::Ready(look, _) => Some(look.ink),
                _ => None,
            };
            (key.tex.source.to_string(), ink)
        });
        let mut known: Vec<_> = known.collect();
        known.sort();
        known
    }

    /// How many formulas are known that cannot be drawn.
    pub(crate) fn failures(&self) -> usize {
        self.failed.len()
    }

    /// Whether a thread was ever made for the formulas.
    pub(crate) fn has_worker(&self) -> bool {
        self.worker.get().is_some()
    }

    /// How often the page was built.
    pub(crate) fn times_built(&self) -> u64 {
        self.built.get()
    }

    /// Whether nothing of a document is left: no picture, no failure and no job.
    pub(crate) fn is_empty(&self) -> bool {
        let is_idle = self.worker.get().is_none_or(|worker| worker.waiting() == 0);
        self.entries.borrow().is_empty() && self.failed.is_empty() && is_idle
    }

    /// Has each picture that is there count as one that takes so many MiB.
    pub(crate) fn count_as(&mut self, mib: usize) {
        for entry in self.entries.get_mut().values_mut() {
            if let Drawing::Ready(_, drawn) = &mut entry.drawing {
                drawn.bytes = mib * MIB;
            }
        }
        self.trim();
    }
}

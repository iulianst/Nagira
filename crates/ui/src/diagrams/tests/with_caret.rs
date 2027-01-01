//! The diagram with the caret, which a thread of its own draws.

use super::*;

const OWNER: Owner = (1, 1);
const OTHER: Owner = (1, 2);

const ROOM: Room = Room {
    width: 500.0,
    scale: 1.0,
};

impl Trial {
    /// Builds the row of the diagram with the caret.
    fn open(&self, code: &str) -> Option<Seen> {
        self.diagrams.row_built();
        let shown = self.diagrams.get_open(OWNER, code, LIGHT);
        let last = self.diagrams.follow_open(OWNER, code, &shown, ROOM);
        last.or(match shown {
            Shown::Picture(picture) => Some(Seen::now(picture)),
            _ => None,
        })
    }

    /// The same, once its drawing is there.
    fn opened(&mut self, code: &str) -> Arc<Picture> {
        self.open(code);
        assert_eq!(self.signals.begins().0, code);
        assert!(self.next());
        self.diagrams.swap_open(OWNER, code);
        let seen = self.open(code).expect("a drawing");
        assert!(!seen.is_old);
        seen.picture
    }

    fn own(&self) -> Ref<'_, Drawer> {
        Ref::map(self.diagrams.own.borrow(), |own| {
            own.worker.get().expect("a worker")
        })
    }
}

#[test]
fn only_the_last_code_waits() {
    let mut t = trial(LONG);
    t.opened("first");
    t.open("0");
    assert_eq!(t.signals.begins().0, "0");
    for number in 1..100 {
        t.open(&number.to_string());
    }
    assert_eq!(t.own().waiting(), 1);
    assert!(t.next());
    assert_eq!(t.signals.begins().0, "99");
    assert!(t.next());
    assert!(!t.diagrams.is_asking());
    assert!(t.signals.begun.try_recv().is_err());
}

#[test]
fn nothing_of_the_way_is_kept() {
    let mut t = trial(LONG);
    t.drawn("another", LIGHT);
    t.opened("first");
    for number in 0..50 {
        t.opened(&number.to_string());
        t.open(&format!("{number} on the way"));
        t.signals.begins();
        assert!(t.next());
        assert!(t.diagrams.count() <= 4, "{:?}", t.diagrams.codes());
    }
}

#[test]
fn the_newest_drawing_that_came_shows_while_newer_code_waits() {
    let mut t = trial(LONG);
    t.opened("a");
    t.open("ab");
    t.signals.begins();
    let seen = t.open("abc").expect("the last one");
    assert!(seen.is_old);
    assert!(t.next());
    let swap = t.diagrams.swap_open(OWNER, "abc").expect("another one");
    assert!(swap.old.is_old && swap.new.is_old);
    let seen = t.open("abc").expect("the newer one");
    assert!(seen.is_old && Arc::ptr_eq(&seen.picture, &swap.new.picture));
    assert!(t.diagrams.swap_open(OWNER, "abc").is_none());
    t.signals.begins();
    assert!(t.next());
    let swap = t.diagrams.swap_open(OWNER, "abc").expect("the last one");
    assert!(swap.old.is_old && !swap.new.is_old);
}

#[test]
fn an_older_drawing_never_comes_back() {
    let mut t = trial(LONG);
    let first = t.opened("a");
    t.open("ab");
    t.signals.begins();
    // An undo before the drawing is there.
    assert!(!t.open("a").expect("the first one").is_old);
    t.next();
    assert!(t.diagrams.swap_open(OWNER, "a").is_none());
    t.open("ac");
    assert!(t.diagrams.swap_open(OWNER, "ac").is_none());
    let seen = t.open("ac").expect("the last one");
    assert!(Arc::ptr_eq(&seen.picture, &first));
}

#[test]
fn a_very_large_drawing_waits_for_a_pause() {
    // By the lines of text, whether a letter was typed, and how long the drawing waits.
    for (code, is_typed, waits) in [
        (LARGE, true, true),
        (SMALLER, true, false),
        (LARGE, false, false),
    ] {
        let mut t = trial(LONG);
        t.opened("a");
        if is_typed {
            t.diagrams.typed(code.to_owned(), 10.0);
        }
        t.open(code);
        t.signals.begins();
        t.signals.let_go();
        t.signals.ends();
        assert_eq!(t.diagrams.take_arrived(10.1), !waits, "{code}");
        assert_eq!(t.diagrams.is_asking(), waits);
        assert_eq!(t.open(code).expect("one").is_old, waits);
        let left = t.diagrams.pause_left(10.1);
        assert_eq!(left.is_some_and(|left| (left - 0.2).abs() < 0.001), waits);
        if waits {
            assert!(!t.diagrams.take_arrived(10.29));
            assert!(t.diagrams.take_arrived(10.31));
            assert!(!t.open(code).expect("one").is_old);
            assert_eq!(t.diagrams.pause_left(10.31), None);
        }
    }
}

#[test]
fn another_letter_or_action_moves_or_ends_the_pause() {
    let mut t = trial(LONG);
    t.opened("a");
    t.diagrams.typed(LARGE.to_owned(), 10.0);
    t.open(LARGE);
    t.signals.begins();
    t.signals.let_go();
    t.signals.ends();
    assert!(!t.diagrams.take_arrived(10.2));
    let next = format!("{LARGE}b");
    t.diagrams.typed(next.clone(), 10.25);
    t.open(&next);
    t.signals.begins();
    assert!(!t.diagrams.take_arrived(10.5));
    // An undo is no letter.
    t.open("a");
    t.diagrams.take_arrived(10.5);
    assert_eq!(t.diagrams.pause_left(10.5), None);
}

#[test]
fn a_slow_diagram_leaves_one_thread() {
    let mut t = trial(SHORT);
    t.open("slow");
    t.signals.begins();
    t.signals.ends();
    assert!(t.diagrams.take_arrived(0.0));
    let shown = t.diagrams.get_open(OWNER, "slow", LIGHT);
    assert_eq!(failure(shown), Some(Failure::TooLarge));
    t.open("next");
    t.own().wait_until_held_up();
    // The threads for the others are free.
    t.get("another", LIGHT);
    assert_eq!(t.signals.begins().0, "another");
}

#[test]
fn leaving_does_not_flash() {
    let mut t = trial(LONG);
    let first = t.opened("a");
    for is_begun in [true, false] {
        t.open("ab");
        t.signals.begins();
        let code = if is_begun { "ab" } else { "abc" };
        t.open(code);
        t.diagrams.leave_open(OTHER);
        let Shown::Last(last) = t.get(code, LIGHT) else {
            panic!("the last drawing goes");
        };
        assert!(Arc::ptr_eq(&last, &first));
        t.signals.let_go();
        t.signals.ends();
        t.diagrams.take_arrived(0.0);
        if !is_begun {
            assert_eq!(t.signals.begins().0, code);
            assert!(t.next());
        }
        picture(&t.get(code, LIGHT));
        t.diagrams.keep(["a"].into_iter());
        t.open("a");
    }
}

#[test]
fn the_last_drawing_goes_too_when_it_is_out_of_view() {
    let mut t = trial(LONG);
    // What was not understood in it is not in the code of now.
    t.opened("a ??");
    t.open("ab");
    t.signals.begins();
    t.open("abc");
    t.diagrams.leave_open(OTHER);
    t.diagrams.let_go();
    assert!(matches!(t.get("abc", LIGHT), Shown::Room(SIZE, 0)));
}

#[test]
fn a_drawing_that_waits_shows_when_the_caret_leaves() {
    let mut t = trial(LONG);
    t.opened("a");
    t.diagrams.typed(LARGE.to_owned(), 10.0);
    t.open(LARGE);
    t.signals.begins();
    t.signals.let_go();
    t.signals.ends();
    assert!(!t.diagrams.take_arrived(10.0));
    t.diagrams.leave_open(OTHER);
    picture(&t.get(LARGE, LIGHT));
    assert!(!t.diagrams.is_asking());
}

#[test]
fn the_thread_stays_while_the_caret_does() {
    for end in [
        |diagrams: &mut Diagrams| diagrams.leave_open(OTHER),
        Diagrams::drop_waiting,
        Diagrams::clear,
    ] {
        let mut t = trial(LONG);
        for number in 0..10 {
            t.opened(&number.to_string());
        }
        assert_eq!(t.threads.lock().expect("no panic").len(), 1);
        end(&mut t.diagrams);
        t.own().wait_until_idle();
    }
}

#[test]
fn what_the_diagram_before_asked_for_never_shows_in_the_next() {
    let mut t = trial(LONG);
    let next = t.drawn("next", LIGHT);
    t.opened("a");
    t.open("ab");
    t.signals.begins();
    t.diagrams.leave_open(OTHER);
    let open = |t: &Trial, code: &str| {
        t.diagrams.row_built();
        let shown = t.diagrams.get_open(OTHER, code, LIGHT);
        t.diagrams.follow_open(OTHER, code, &shown, ROOM)
    };
    assert!(open(&t, "next").is_none());
    open(&t, "next one");
    t.signals.let_go();
    t.signals.ends();
    t.diagrams.take_arrived(0.0);
    assert!(t.diagrams.swap_open(OTHER, "next one").is_none());
    let seen = open(&t, "next one").expect("the last one");
    assert!(Arc::ptr_eq(&seen.picture, &next));
    picture(&t.get("ab", LIGHT));
}

#[test]
fn the_drawing_of_the_code_of_now_waits_on_when_a_newer_one_comes() {
    for is_kept in [true, false] {
        let mut t = trial(LONG);
        t.opened("a");
        t.diagrams.typed(LARGE.to_owned(), 10.0);
        t.open(LARGE);
        t.signals.begins();
        let longer = format!("{LARGE}b");
        t.diagrams.typed(longer.clone(), 10.1);
        t.open(&longer);
        // The letter is deleted again before any drawing is there.
        t.diagrams.typed(LARGE.to_owned(), 10.2);
        if !is_kept {
            t.diagrams.keep(["a", LARGE].into_iter());
        }
        t.open(LARGE);
        for _ in 0..2 {
            t.signals.let_go();
            t.signals.ends();
            assert!(!t.diagrams.take_arrived(10.3));
        }
        assert!(t.diagrams.is_asking());
        assert!(t.diagrams.take_arrived(10.6));
        assert!(!t.open(LARGE).expect("one").is_old);
        assert!(!t.diagrams.is_asking());
    }
}

#[test]
fn a_drawing_that_was_asked_for_twice_shows() {
    let mut t = trial(LONG);
    t.opened("a");
    let other = format!("{LARGE}b");
    t.diagrams.typed(LARGE.to_owned(), 10.0);
    t.open(LARGE);
    t.signals.begins();
    t.open(&other);
    // The page looks through what it still has, and forgets the one that is being drawn.
    t.diagrams.keep(std::iter::once(&*other));
    t.diagrams.typed(LARGE.to_owned(), 10.1);
    t.open(LARGE);
    t.signals.let_go();
    t.signals.ends();
    assert!(!t.diagrams.take_arrived(10.2));
    assert_eq!(t.signals.begins().0, LARGE);
    t.signals.let_go();
    t.signals.ends();
    assert!(!t.diagrams.take_arrived(10.2));
    assert!(t.diagrams.is_asking());
    assert!(t.diagrams.take_arrived(10.5), "it shows after the pause");
    assert!(!t.open(LARGE).expect("one").is_old);
}

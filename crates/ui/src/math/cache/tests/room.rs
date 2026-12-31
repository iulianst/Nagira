//! What is drawn when the pictures of the page take more memory than they can have.

use super::*;
use crate::State;

#[test]
fn a_formula_without_room_waits() {
    let mut t = trial();
    let page = [("a", 100), ("b", 50)];
    t.settle(&page[..1]);
    assert_eq!(t.settle(&page), 1);
    assert!(t.formulas.is_crowded);
    let revision = t.formulas.revision;
    for _ in 0..5 {
        assert_eq!(t.page(&page), [Some(100), None]);
        assert!(t.is_woken());
        assert!(!t.formulas.take_arrived());
        assert!(!t.is_woken() && !t.is_asking());
    }
    assert_eq!(t.formulas.revision, revision);
    // Edit mode shows its source then, and not an empty place that stays.
    let shown = t.formulas.get(&key("b"), look(50));
    assert!(matches!(shown, Shown::NoRoom));
    // Another size is drawn once to find out how large it is.
    assert_eq!(t.settle(&[("a", 100), ("b", 20)]), 1);
    assert_eq!(t.page(&[("a", 100), ("b", 20)]), [Some(100), Some(20)]);
    assert!(!t.formulas.is_crowded);
}

#[test]
fn the_old_picture_of_a_formula_does_not_count() {
    let mut t = trial();
    t.settle(&[("a", 100)]);
    t.settle(&[("a", 120)]);
    assert_eq!(t.page(&[("a", 120)]), [Some(120)]);
    t.settle(&[("a", 130)]);
    assert_eq!(t.page(&[("a", 130)]), [Some(120)], "stretched");
    assert!(t.formulas.is_crowded);
    // Dark letters cannot be seen on a dark page.
    let light = look_in(130, LIGHT);
    let build = |t: &Trial| {
        t.formulas.page_is_built();
        mib(&t.formulas.get(&key("a"), light))
    };
    assert_eq!(build(&t), None);
    t.settle_with(|t| {
        build(t);
    });
    assert_eq!(build(&t), None);
    assert_eq!(t.kept(), 0);
}

#[test]
fn a_picture_that_shrinks_makes_room() {
    let mut t = trial();
    t.settle(&[("a", 100)]);
    t.settle(&[("a", 100), ("b", 50)]);
    let page = [("a", 60), ("b", 50)];
    assert_eq!(t.settle(&page), 2);
    assert_eq!(t.page(&page), [Some(60), Some(50)]);
}

#[test]
fn a_row_that_goes_makes_room() {
    let mut t = trial();
    t.settle(&[("a", 100)]);
    t.settle(&[("a", 100), ("b", 50)]);
    while t.begun.try_recv().is_ok() {}
    assert_eq!(t.page(&[("b", 50)]), [None]);
    assert!(t.is_woken(), "nothing else would look for room");
    let revision = t.formulas.revision;
    assert!(!t.formulas.take_arrived(), "it shows the same until then");
    assert_eq!(t.formulas.revision, revision);
    // Building the page does not drop it.
    assert_eq!(t.page(&[("b", 50)]), [None]);
    assert_eq!(t.begins(), ("b".to_owned(), 50));
    assert!(t.next());
    assert_eq!(t.page(&[("b", 50)]), [Some(50)]);
    assert!(!t.formulas.is_crowded);
    t.nothing_else_begins();
}

#[test]
fn room_that_is_not_filled_yet_is_not_settled() {
    let mut t = trial();
    t.settle(&[("a", 100)]);
    t.settle(&[("a", 100), ("b", 50)]);
    let is_settled = |t: &mut Trial| {
        let formulas = mem::take(&mut t.formulas);
        let s = State {
            formulas,
            ..State::default()
        };
        let is_settled = crate::is_settled(&s);
        t.formulas = s.formulas;
        is_settled
    };
    assert!(is_settled(&mut t), "without room there is nothing to do");
    t.page(&[("b", 50)]);
    assert!(!t.is_asking());
    assert!(!is_settled(&mut t), "it has room now");
    t.formulas.take_arrived();
    assert!(!is_settled(&mut t), "it is drawn again");
    t.next();
    assert_eq!(t.page(&[("b", 50)]), [Some(50)]);
    assert!(!t.formulas.take_arrived(), "the page stays as it is");
    assert!(is_settled(&mut t));
}

#[test]
fn a_formula_without_room_is_forgotten_with_its_row() {
    let mut t = trial();
    t.settle(&[("a", 100)]);
    t.settle(&[("a", 100), ("b", 50)]);
    t.page(&[("a", 100)]);
    assert!(!t.formulas.take_arrived());
    assert!(!t.formulas.is_crowded && !t.has("b"));
    assert_eq!(t.settle(&[("a", 100), ("b", 50)]), 1);
}

#[test]
fn no_more_are_drawn_again_than_there_is_room_for() {
    let mut t = trial();
    t.settle(&[("a", 120)]);
    let page = [("a", 120), ("b", 40), ("c", 40), ("d", 40), ("e", 40)];
    assert_eq!(t.settle(&page), 4);
    // Three have room, and each time the page is built it is the same three.
    t.page(&page[1..]);
    for _ in 0..3 {
        assert!(!t.formulas.take_arrived());
        t.page(&page[1..]);
    }
    assert_eq!(t.settle(&page[1..]), 3);
    assert_eq!(t.kept(), 120);
}

#[test]
fn after_a_zoom_out_there_is_room_for_all() {
    let mut t = trial();
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let mut page = names.map(|name| (name, 12)).to_vec();
    t.settle(&page);
    page.push(("large", 20));
    t.settle(&page);
    assert!(t.formulas.is_crowded);
    let mut small = names.map(|name| (name, 3)).to_vec();
    // The last one that is asked for is drawn first, when the others still have their old pictures.
    small.push(("large", 5));
    t.settle(&small);
    let shown = t.page(&small);
    assert_eq!(shown[..10], [Some(3); 10]);
    assert_eq!(shown[10], Some(5));
    assert!(!t.is_asking() && !t.formulas.is_crowded);
}

#[test]
fn pictures_out_of_view_go_without_an_arrival() {
    let mut t = trial();
    t.settle(&[("a", 60), ("b", 60)]);
    assert_eq!(t.kept(), 120);
    t.page(&[]);
    assert!(t.is_woken());
    assert!(!t.formulas.take_arrived());
    assert_eq!(t.kept(), 0);
    t.page(&[]);
    assert!(!t.is_woken());
}

#[test]
fn another_mode_drops_what_waits() {
    let mut t = trial();
    t.settle(&[("a", 100)]);
    t.settle(&[("a", 100), ("b", 50)]);
    while t.begun.try_recv().is_ok() {}
    t.page(&[("a", 100), ("b", 50), ("c", 50)]);
    t.begins();
    t.page(&[("a", 100), ("b", 50), ("c", 50), ("d", 1)]);
    let revision = t.formulas.revision;
    t.formulas.drop_waiting();
    assert_eq!((t.waiting(), t.kept()), (0, 0));
    assert!(!t.has("b") && !t.has("d"));
    assert!(!t.formulas.is_crowded);
    assert!(!t.next(), "no row shows it");
    assert!(!t.formulas.is_crowded);
    assert!(t.kept() <= KEPT_BYTES / MIB);
    assert_eq!(t.formulas.revision, revision);
    assert_eq!(t.page(&[("d", 1)]), [None]);
    assert_eq!(t.begins(), ("d".to_owned(), 1));
}

#[test]
fn pictures_that_wait_to_be_taken_have_a_limit() {
    let mut t = trial();
    t.page(&[("a", 60), ("b", 60), ("c", 60)]);
    let mut last = String::new();
    for _ in 0..3 {
        last = t.begins().0;
        t.ends();
    }
    assert_eq!(t.untaken.load(Ordering::SeqCst), 120 * MIB);
    // The last one had no room on its way. Now that it is alone on the page, it is drawn again.
    let page = [(&*last, 60)];
    assert_eq!(t.page(&page), [None]);
    assert!(t.formulas.take_arrived());
    assert_eq!(t.untaken.load(Ordering::SeqCst), 0);
    assert_eq!(t.settle(&page), 1);
    assert_eq!(t.page(&page), [Some(60)]);
}

//! When formulas are drawn, and when they are let go.

use rune::{Key, KeyEvent, Mods};

use super::*;
use crate::math::LET_GO_AFTER;
use crate::page::tests::click_at;

/// Many paragraphs, with a formula after them.
fn formula_at_the_end() -> String {
    long_document(200) + "$z$\n"
}

/// So many paragraphs with a formula of their own.
fn many_formulas(count: usize) -> String {
    let formulas = (0..count).map(|i| format!("Formula $x_{{{i}}}$ here.\n\n"));
    formulas.collect::<Vec<_>>().concat()
}

#[test]
fn a_document_without_formulas_costs_nothing() {
    let mut page = shown(&long_document(200));
    page.scroll(100_000.0);
    assert!(page.rt.state.scroll_y > 0.0);
    assert!(!page.rt.state.formulas.has_worker());
}

#[test]
fn a_formula_is_drawn_when_it_comes_near() {
    let mut page = shown(&formula_at_the_end());
    assert!(!page.rt.state.formulas.has_worker());
    for _ in 0..50 {
        page.scroll(2_000.0);
    }
    assert!(page.rt.state.formulas.has_worker());
    page.wait();
    assert_eq!(page.pictures().len(), 1);
}

#[test]
fn a_select_all_and_what_follows_ask_for_no_more_formulas() {
    let mut page = drawn(&many_formulas(500));
    let before = page.rt.state.formulas.known().len();
    page.rt.key(primary('a'));
    settle(&mut page.rt);
    page.rt.pointer_move(500.0, 300.0);
    page.rt.pointer_move(510.0, 320.0);
    page.rt.update(|_, _| ());
    settle(&mut page.rt);
    // The selection ends in the last row, so that one is built too.
    assert!(page.rt.state.formulas.known().len() <= before + 1);
}

#[test]
fn a_copy_of_all_leaves_no_jobs_behind() {
    let mut page = drawn(&many_formulas(500));
    let before = page.rt.state.formulas.known().len();
    let board = rune::clipboard::memory();
    page.rt.use_clipboard(&board);
    page.rt.key(primary('a'));
    settle(&mut page.rt);
    page.rt.key(primary('c'));
    settle(&mut page.rt);
    let copied = board.content().expect("a copy");
    assert_eq!(copied.text().lines().count(), 500);
    page.wait();
    let after = page.rt.state.formulas.known().len();
    assert!(after < before + 100, "{before} {after}");
}

#[test]
fn another_document_takes_the_formulas_away() {
    let mut page = drawn("$x$ $\\foo$\n");
    assert!(!page.rt.state.formulas.is_empty());
    page.open("plain\n");
    assert!(page.rt.state.formulas.is_empty());
}

#[test]
fn a_document_changed_on_disk_keeps_its_formulas() {
    let mut page = drawn("$x$ $\\foo$\n");
    page.rt
        .update(|s, _| s.show_loaded(loaded("$x$ $\\foo$ new\n")));
    settle(&mut page.rt);
    assert!(!page.rt.state.formulas.is_asking());
    assert_eq!(page.pictures().len(), 1);
}

#[test]
fn source_edit_draws_no_formulas() {
    const MARKDOWN: &str = "a $x^2$ b\n\n$$\ny\n$$\n\n| $z$ |\n| --- |\n";
    let mut s = State::new(Vec::new());
    s.mode = Mode::Source;
    s.show_loaded(loaded(MARKDOWN));
    let page = window(s);
    assert_eq!(page.pictures(), NONE);
    assert!(!page.rt.state.formulas.has_worker());
    // What still waits when the mode changes is dropped.
    let mut page = shown(MARKDOWN);
    page.show(Mode::Source);
    while page.rt.state.formulas.is_asking() {
        page.take_next();
    }
    assert_eq!(page.pictures(), NONE);
    page.show(Mode::Read);
    page.wait();
    assert_eq!(page.pictures().len(), 3);
}

#[test]
fn a_scroll_builds_the_view_only_when_it_makes_room() {
    let mut page = drawn(&many_formulas(200));
    let before = page.rt.state.formulas.times_built();
    page.scroll(500.0);
    assert!(page.rt.state.scroll_y > 0.0);
    assert_eq!(page.rt.state.formulas.times_built(), before);
    page.rt.state.formulas.is_crowded = true;
    page.scroll(500.0);
    assert!(page.rt.state.formulas.times_built() > before);
}

#[test]
fn pictures_that_were_scrolled_away_are_let_go_a_while_later() {
    let mut page = drawn(&many_formulas(400));
    page.rt.state.formulas.count_as(4);
    let before = page.rt.state.formulas.known().len();
    let built = page.rt.state.formulas.times_built();
    // Each step is far shorter than the wait, and all of them make one build.
    let mut time = 0.0;
    while time < LET_GO_AFTER * 0.8 {
        page.rt.wheel(500.0, 400.0, -150.0);
        for _ in 0..12 {
            page.rt.frame(FRAME);
            time += FRAME;
        }
    }
    assert_eq!(page.rt.state.formulas.times_built(), built);
    assert!(page.rt.next_wake().is_some(), "the app is to be woken");
    while time < LET_GO_AFTER * 1.2 {
        page.rt.frame(FRAME);
        time += FRAME;
    }
    assert!(page.poll(), "the page is built for what it can let go");
    // Not with a poll, since a picture can arrive at any time.
    let formulas = &mut page.rt.state.formulas;
    assert!(!formulas.is_time_to_let_go(f64::MAX), "only once");
    settle(&mut page.rt);
    page.rest();
    let known = page.rt.state.formulas.known();
    assert!(!known.iter().any(|(tex, _)| tex == "x_{0}"), "{known:?}");
    assert!(known.len() < before + 40);
}

#[test]
fn small_pictures_need_no_build_after_a_scroll() {
    let mut page = drawn(&many_formulas(200));
    page.scroll(500.0);
    page.wait();
    let built = page.rt.state.formulas.times_built();
    for _ in 0..240 {
        page.rt.frame(FRAME);
        page.poll();
    }
    assert_eq!(page.rt.state.formulas.times_built(), built);
}

#[test]
fn nothing_glides_when_a_formula_arrives() {
    let markdown = "above\n\n$$\n\\frac{\\frac{a}{b}}{\\frac{c}{d}}\n$$\n\nbelow\n";
    let mut page = shown(markdown);
    while page.rt.state.formulas.is_asking() {
        page.take_next();
    }
    page.rt.frame(FRAME);
    let at_once = page.text("below").rect;
    settle(&mut page.rt);
    let later = page.text("below").rect;
    assert!(is_near(at_once[1], later[1]), "{at_once:?} {later:?}");
}

#[test]
fn a_checked_task_keeps_the_formulas() {
    let mut page = drawn("- [ ] a $x$\n- [ ] b $y$\n");
    let before = page.pictures();
    assert_eq!(before.len(), 2);
    page.rt.update(|s, _| {
        s.items = nagira_render::reading_items("- [x] a $x$\n- [ ] b $y$\n");
        s.items_revision += 1;
    });
    settle(&mut page.rt);
    assert!(!page.rt.state.formulas.is_asking());
    // The check mark is a picture too if only a font of emoji has it.
    let after = page.pictures();
    for [_, _, width, height] in before {
        let is_there = after.iter().any(|[_, _, w, h]| [*w, *h] == [width, height]);
        assert!(is_there, "{after:?} without {width} x {height}");
    }
}
#[test]
fn only_so_many_formulas_of_a_text_are_drawn() {
    let many: Vec<String> = (0..250).map(|i| format!("$x_{{{i}}}$ ")).collect();
    let page = shown(&many.concat());
    assert_eq!(page.rt.state.formulas.known().len(), 200);
}

#[test]
fn typing_beside_formulas_in_edit_mode_changes_one_byte() {
    let before = "a $x^2$ b\n\n$$\ny\n$$\n";
    let mut s = State::new(Vec::new());
    s.mode = Mode::Edit;
    s.show_loaded(loaded(before));
    let mut page = window(s);
    page.wait();
    let [left, top, width, height] = page.pictures()[0];
    click_at(&mut page.rt, left + width - 1.0, top + height / 2.0);
    page.rt.key(KeyEvent {
        key: Key::Text(",".into()),
        mods: Mods::default(),
    });
    settle(&mut page.rt);
    let doc = page.rt.state.doc.as_ref().expect("a document");
    assert_eq!(doc.text(), before.replacen("$ b", "$, b", 1));
}

#[test]
fn what_is_scrolled_to_is_drawn_also_when_rune_checks_the_scroll() {
    let mut page = drawn(&many_formulas(300));
    page.rt.check_live_only(true);
    page.scroll(1500.0);
    page.scroll(1500.0);
    page.wait();
    let rt = &page.rt;
    let texts = rt.elements().into_iter().filter(|e| {
        let is_formula = e.text.as_deref().is_some_and(|t| t.starts_with("Formula"));
        is_formula && e.rect[1] > 80.0 && e.rect[1] < 600.0
    });
    let texts = texts.count();
    assert!(texts > 5);
    assert!(page.pictures().len() >= texts, "{texts}");
}

#[test]
fn a_formula_that_is_drawn_is_settled() {
    let mut page = shown("$x$\n");
    assert!(!is_settled(&page.rt.state));
    page.wait();
    assert!(is_settled(&page.rt.state));
}

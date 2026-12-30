//! What the engine and Rune make of a formula, and when they wake the app.

use super::*;

#[test]
fn the_engine_draws_in_the_background() {
    let (wake, wakes) = waker();
    let mut formulas = Formulas::default();
    formulas.start(wake);
    let mut drawn = |em: f32| {
        let look = Look::new(em, Color::srgb_u8(0, 0, 0));
        loop {
            formulas.page_is_built();
            if let Shown::Drawn(drawn) = formulas.get(&key("x^2"), look)
                && formulas.entries.borrow()[&key("x^2")].asked.is_none()
            {
                return drawn;
            }
            wakes.recv_timeout(LONG).expect("the formula arrives");
            formulas.take_arrived();
        }
    };
    let (small, large) = (drawn(26.0), drawn(52.0));
    assert_eq!(small.size, large.size);
    let (width, height) = small.image.pixels().size();
    assert!(width > 26 && height > 26);
    assert!(small.bytes > (width * height * 4) as usize);
    assert!(large.image.pixels().size().0 > width);
    formulas.worker.get().expect("a worker").wait_until_idle();
}

#[test]
fn a_picture_that_no_row_shows_draws_nothing() {
    let (wake, wakes) = waker();
    let mut formulas = Formulas::default();
    formulas.start(wake);
    formulas.page_is_built();
    formulas.get(&key("x^2"), Look::new(26.0, Color::srgb_u8(0, 0, 0)));
    formulas.page_is_built();
    let is_asked = |formulas: &Formulas| {
        let entries = formulas.entries.borrow();
        entries.values().any(|entry| entry.asked.is_some())
    };
    while is_asked(&formulas) {
        // Rune wakes the app too, when it has taken the picture.
        wakes.recv_timeout(LONG).expect("the formula arrives");
        assert!(!formulas.take_arrived());
    }
}

#[test]
fn a_large_picture_is_drawn_when_it_is_ready() {
    let (wake, wakes) = waker();
    let mut formulas = Formulas::default();
    formulas.start(wake);
    let look = Look::new(200.0, Color::srgb_u8(0, 0, 0));
    formulas.page_is_built();
    while !matches!(formulas.get(&key("x+y+z"), look), Shown::Drawn(_)) {
        wakes.recv_timeout(LONG).expect("the formula arrives");
        formulas.take_arrived();
    }
    // A test has no graphics card, which would get the picture now and wake the app.
    let is_drawable = formulas.is_drawable.clone();
    is_drawable.store(true, Ordering::SeqCst);
    assert!(formulas.take_arrived());
    formulas.page_is_built();
    is_drawable.store(true, Ordering::SeqCst);
    assert!(!formulas.take_arrived(), "no row shows it");
}

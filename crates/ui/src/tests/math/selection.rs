//! Selecting and copying formulas.

use rune::clipboard::MemoryClipboard;

use super::*;

/// What Read mode shows for each of these is one formula. Each with the text that it copies as.
const ALONE: [(&str, &str); 7] = [
    ("$$x$$", "$$x$$"),
    ("$$\nx + y\n$$", "$$\nx + y\n$$"),
    ("$$\na % note\n+b\n$$", "$$\na % note\n+b\n$$"),
    ("> $$\n> a\n> +b\n> $$", "$$\na\n+b\n$$"),
    ("```math\nx\n```", "x"),
    ("```math\na\n+b\n```", "a\n+b"),
    ("```math\n\na\n+b\n```", "\na\n+b"),
];

/// Texts with formulas in them, and what they copy as.
const WITHIN: [(&str, &str); 6] = [
    ("a $x^2$ b", "a $x^2$ b"),
    ("a $`x`$ b", "a $`x`$ b"),
    ("# a $x$", "a $x$"),
    ("[a $x$ b](https://example.com)", "a $x$ b"),
    ("- a $x$ b", "• a $x$ b"),
    ("$x$", "$x$"),
];

fn with_clipboard(page: &mut Page) -> MemoryClipboard {
    let board = rune::clipboard::memory();
    page.rt.use_clipboard(&board);
    board
}

/// Presses the shortcut that copies. Returns the plain and the formatted text.
fn copy(page: &mut Page, board: &MemoryClipboard) -> (String, String) {
    page.rt.key(primary('c'));
    page.rt.frame(FRAME);
    let content = board.content().expect("something is copied");
    let html = content.html().unwrap_or_default();
    (content.text().to_owned(), html.to_owned())
}

fn around(source: &str) -> String {
    format!("above\n\n{source}\n\nbelow\n")
}

/// Drags from `from` to `to`, with nothing selected before, which would be dragged along.
fn select(page: &mut Page, from: (f32, f32), to: (f32, f32)) {
    let empty = (from.0, WINDOW.1 - 5.0);
    page.rt.pointer_move(empty.0, empty.1);
    page.rt.pointer_down(empty.0, empty.1);
    page.rt.pointer_up(empty.0, empty.1);
    page.rt.frame(1.0);
    page.rt.pointer_move(from.0, from.1);
    drag(&mut page.rt, from, to);
}

#[test]
fn a_copy_of_all_has_the_source_of_each_formula() {
    for (source, text) in ALONE.into_iter().chain(WITHIN) {
        for is_drawn in [false, true] {
            let mut page = shown(&around(source));
            if is_drawn {
                page.wait();
            }
            let board = with_clipboard(&mut page);
            page.rt.key(primary('a'));
            page.rt.frame(FRAME);
            let (plain, html) = copy(&mut page, &board);
            assert_eq!(plain, format!("above\n{text}\nbelow"), "{is_drawn}");
            for line in text.lines() {
                assert!(html.contains(line), "{is_drawn}: {line:?} in {html:?}");
            }
        }
    }
}

#[test]
fn a_math_block_is_copied_as_code_with_formats() {
    let source = around("```math\na % note\n  +b\n```");
    for is_drawn in [false, true] {
        let mut page = shown(&source);
        if is_drawn {
            page.wait();
        }
        let board = with_clipboard(&mut page);
        page.rt.key(primary('a'));
        page.rt.frame(FRAME);
        let (_, html) = copy(&mut page, &board);
        let code = "<pre><code>a % note<br>  +b</code></pre>";
        assert!(html.contains(code), "{is_drawn}: {html}");
    }
}

#[test]
fn a_formula_of_space_alone_is_copied_too() {
    let mut page = drawn(&around("$$\\quad$$"));
    page.rt.key(primary('a'));
    page.rt.frame(FRAME);
    let selected = page.rt.selected_text();
    assert_eq!(selected.as_deref(), Some("above\n$$\\quad$$\nbelow"));
}

#[test]
fn a_selection_stays_when_the_formula_arrives() {
    for (source, text) in ALONE.into_iter().chain(WITHIN) {
        let mut page = shown(&around(source));
        let board = with_clipboard(&mut page);
        let from = page.text("above").rect;
        let to = page.text("below").rect;
        select(
            &mut page,
            (from[0] + 0.5, from[1] + 5.0),
            (to[0] + to[2], to[1] + 5.0),
        );
        let before = page.rt.selected_text();
        assert_eq!(
            before.as_deref(),
            Some(format!("above\n{text}\nbelow").as_str())
        );
        page.wait();
        assert_eq!(page.pictures().len(), 1, "{source}");
        assert_eq!(page.rt.selected_text(), before, "{source}");
        assert_eq!(copy(&mut page, &board).0, format!("above\n{text}\nbelow"));
    }
}

#[test]
fn a_selection_in_a_cell_stays_when_its_formula_arrives() {
    let mut page = shown("| a | b |\n| --- | --- |\n| c $x$ d | e |\n");
    page.rt.key(primary('a'));
    page.rt.frame(FRAME);
    let before = page.rt.selected_text();
    assert_eq!(before.as_deref(), Some("a\tb\nc $x$ d\te"));
    page.wait();
    assert_eq!(page.pictures().len(), 1);
    assert_eq!(page.rt.selected_text(), before);
}

#[test]
fn a_drag_takes_a_formula_as_a_whole_or_not_at_all() {
    for (source, text) in ALONE {
        let mut page = drawn(&around(source));
        let above = page.text("above").rect;
        let below = page.text("below").rect;
        let [x, y, w, h] = page.picture();
        let (left, right) = (x + w * 0.25, x + w * 0.75);
        let (start, end) = (
            (above[0] + 0.5, above[1] + 5.0),
            (below[0] + below[2], below[1] + 5.0),
        );
        // At the top and the bottom of the picture too.
        for at in [0.2, 0.5, 0.8].map(|share| y + h * share) {
            select(&mut page, start, (right, at));
            let selected = page.rt.selected_text().unwrap_or_default();
            assert_eq!(selected, format!("above\n{text}"), "{source}");
            select(&mut page, start, (left, at));
            let selected = page.rt.selected_text().unwrap_or_default();
            assert_eq!(selected.trim_end(), "above", "{source}");
            select(&mut page, end, (left, at));
            let selected = page.rt.selected_text().unwrap_or_default();
            assert_eq!(selected, format!("{text}\nbelow"), "{source}");
            select(&mut page, end, (right, at));
            let selected = page.rt.selected_text().unwrap_or_default();
            assert_eq!(selected.trim_start(), "below", "{source}");
        }
    }
}

#[test]
fn a_drag_over_the_formula_alone_copies_all_of_it() {
    for (source, text) in ALONE {
        let mut page = drawn(&around(source));
        let board = with_clipboard(&mut page);
        let [x, y, w, h] = page.picture();
        let middle = y + h * 0.5;
        select(&mut page, (x + w * 0.2, middle), (x + w * 0.8, middle));
        let (plain, html) = copy(&mut page, &board);
        assert_eq!(plain, text, "{source}");
        assert!(text.lines().all(|line| html.contains(line)), "{html:?}");
    }
}

/// Selects the word at this share of the width of the only formula, and copies it.
fn copy_word(source: &str, share: f32) -> String {
    let mut page = drawn(&around(source));
    let board = with_clipboard(&mut page);
    double_click(&mut page, share);
    copy(&mut page, &board).0
}

/// Selects the word at this share of the width of the only formula.
fn double_click(page: &mut Page, share: f32) {
    let [x, y, w, h] = page.picture();
    let (x, y) = (x + w * share, y + h * 0.5);
    page.rt.pointer_move(x, y);
    for _ in 0..2 {
        page.rt.pointer_down(x, y);
        page.rt.pointer_up(x, y);
        page.rt.frame(FRAME);
    }
}

#[test]
fn a_double_click_copies_the_formula() {
    for (source, text) in ALONE {
        assert_eq!(copy_word(source, 0.3), text, "{source}");
        assert_eq!(copy_word(source, 0.7), text, "{source}");
    }
    // Within a line, the right half belongs to what is after the formula, as for a picture.
    for (source, text) in [
        ("a $x^2 + y$ b", "$x^2 + y$"),
        ("| a |\n| --- |\n| b $x^2$ c |", "$x^2$"),
    ] {
        assert_eq!(copy_word(source, 0.3), text, "{source}");
    }
}

#[test]
fn a_selected_formula_looks_selected() {
    for (source, _) in ALONE {
        let mut page = drawn(&around(source));
        let [x, _, w, _] = page.picture();
        let rects = |page: &Page| {
            let painted = page.rt.instances().iter();
            painted
                .filter(|i| i.params[1] != KIND_IMAGE)
                .map(|i| i.rect)
                .collect::<Vec<_>>()
        };
        let before = rects(&page);
        page.rt.key(primary('a'));
        settle(&mut page.rt);
        let new: Vec<_> = rects(&page)
            .into_iter()
            .filter(|r| !before.contains(r))
            .collect();
        let scale = page.rt.env().scale;
        let middle = (x + w / 2.0) * scale;
        let is_over =
            |r: &[f32; 4]| r[0] <= middle && r[0] + r[2] >= middle && r[2] > w * scale * 0.5;
        assert!(new.iter().any(is_over), "{source}: {new:?}");
    }
}

#[test]
fn a_part_beside_a_formula_copies_as_ever() {
    let mut page = drawn(&around("words $x$ and **more** words"));
    let board = with_clipboard(&mut page);
    let [x, y, w, h] = page.picture();
    let text = page.text("words $x$ and more words").rect;
    let middle = y + h * 0.5;
    select(
        &mut page,
        (x + w + 2.0, middle),
        (text[0] + text[2], middle),
    );
    let (plain, html) = copy(&mut page, &board);
    assert_eq!(plain.trim_start(), "and more words");
    assert!(html.contains("more</") && !html.contains('$'), "{html}");
}

/// Presses twice at `from` and drags to `to`, which selects by words.
fn drag_words(page: &mut Page, from: (f32, f32), to: (f32, f32)) {
    page.rt.pointer_move(from.0, from.1);
    page.rt.pointer_down(from.0, from.1);
    page.rt.pointer_up(from.0, from.1);
    page.rt.frame(FRAME);
    drag(&mut page.rt, from, to);
}

#[test]
fn words_of_a_formula_and_of_other_texts_copy_all_of_it() {
    for (source, before, after) in [
        ("$$x^2 + y$$", "$$x^2 + y$$", "$$x^2 + y$$"),
        (
            "$$\nx + y\n= z\n$$",
            "$$\nx + y\n= z\n$$",
            "$$\nx + y\n= z\n$$",
        ),
        ("```math\nx\n+ y\n```", "x\n+ y", "x\n+ y"),
        ("> - $$x + y$$", "•\n$$x + y$$", "$$x + y$$"),
        ("a $x + y$ b", "a $x + y$", "$x + y$ b"),
        (
            "| a | b |\n| --- | --- |\n| c | d $x + y$ e |",
            "a\tb\nc\td $x + y$",
            "$x + y$ e",
        ),
    ] {
        for (end, copied) in [
            ("above", format!("above\n{before}")),
            ("below", format!("{after}\nbelow")),
        ] {
            let mut page = drawn(&around(source));
            let board = with_clipboard(&mut page);
            let [x, y, w, h] = page.picture();
            let to = centre(page.text(end).rect).1;
            let from = (x + w * 0.3, y + h * 0.5);
            let left = page.text(end).rect[0] + 5.0;
            drag_words(&mut page, from, (left, to));
            assert_eq!(copy(&mut page, &board).0, copied, "{source}");
        }
    }
}

#[test]
fn a_double_click_copies_the_formula_also_when_it_was_scrolled_away() {
    for source in ["$$x^2 + y$$", "a $x^2 + y$ b"] {
        let mut page = drawn(&(around(source) + "\n" + &long_document(200)));
        let board = with_clipboard(&mut page);
        double_click(&mut page, 0.3);
        for _ in 0..5 {
            page.scroll(3_000.0);
        }
        let formula = source.trim_matches(['a', 'b', ' ']);
        assert_eq!(copy(&mut page, &board).0, formula);
    }
}

#[test]
fn a_word_of_a_source_that_is_seen_is_copied_alone() {
    let mut page = drawn(&around("$$\\foo$$"));
    let board = with_clipboard(&mut page);
    let text = page.text("$$\\foo$$").rect;
    let from = (text[0] + 20.0, centre(text).1);
    let to = page.text("above").rect;
    drag_words(&mut page, from, (to[0] + 5.0, centre(to).1));
    let (plain, _) = copy(&mut page, &board);
    assert!(
        plain.starts_with("above\n$") && !plain.ends_with("$$"),
        "{plain}"
    );
}

#[test]
fn a_word_is_copied_alone_when_the_formula_was_let_go() {
    for (before, after) in [("Formula $", "$ here."), ("$$", "$$")] {
        check_words_of_a_source(before, after);
    }
}

/// Copies words of a source that is seen again, after its formula was let go. It stands between these texts.
fn check_words_of_a_source(before: &str, after: &str) {
    let formulas = (0..400).map(|i| format!("{before}x_{{{i}}} + y{after}\n\n"));
    let mut page = drawn(&formulas.collect::<Vec<_>>().concat());
    let board = with_clipboard(&mut page);
    // One alone is too much to keep, so all of them go.
    page.rt.state.formulas.count_as(40);
    page.scroll(5_000.0);
    page.rt.update(|_, _| ());
    settle(&mut page.rt);
    page.poll();
    page.scroll(-5_000.0);
    assert_eq!(page.pictures(), NONE);
    let [x, y, _, h] = page.text(&format!("{before}x_{{0}} + y{after}")).rect;
    let mut copied = Vec::new();
    for step in 0..15_u8 {
        let at = (x + 5.0 + 10.0 * f32::from(step), y + h * 0.5);
        // Else these would be more clicks of the ones before.
        page.rt.frame(1.0);
        page.rt.pointer_move(at.0, at.1);
        for _ in 0..2 {
            page.rt.pointer_down(at.0, at.1);
            page.rt.pointer_up(at.0, at.1);
            page.rt.frame(FRAME);
        }
        let selected = page.rt.selected_text().unwrap_or_default();
        assert_eq!(copy(&mut page, &board).0, selected);
        copied.push(selected);
    }
    assert!(copied.iter().any(|text| text == "x_"), "{copied:?}");
}

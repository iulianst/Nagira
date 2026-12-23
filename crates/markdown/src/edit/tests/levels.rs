//! Lines written with one more quote or item around them.

use super::super::levels::Relevel;
use super::*;

/// The lines of all of `text` with the level that `first` and `rest` write, inside `at` others.
fn with_level(text: &str, at: usize, first: &str, rest: &str) -> String {
    with_other(text, at, 0, first, rest)
}

/// As `with_level`, in place of `drop` levels.
fn with_other(text: &str, at: usize, drop: usize, first: &str, rest: &str) -> String {
    let split = split(text);
    let spot = Spot {
        text,
        ending: dominant(text),
        split: &split,
        piece: 0,
    };
    let change = |_: &Piece| Relevel {
        at,
        drop,
        first: first.to_owned(),
        rest: rest.to_owned(),
    };
    spot.relevel(0, 0..split.pieces.len(), 0, change).0
}

fn quotes(at: usize, before: &str, after: &str) {
    for ending in ENDINGS {
        let [before, after] = [before, after].map(|text| normalize(text, ending));
        assert_eq!(with_level(&before, at, "> ", "> "), after, "{before:?}");
    }
}

#[test]
fn a_new_item_starts_on_the_first_line_of_its_block() {
    for (before, at, after) in [
        ("a\nb\n", 0, "- a\n  b\n"),
        ("> a\n> b\n", 1, "> - a\n>   b\n"),
        ("> a\nb\n", 1, "> - a\nb\n"),
        ("- a\n", 1, "- - a\n"),
        (">\n", 1, "> - \n"),
        (">a\n", 1, ">- a\n"),
        // The first space after a bare `>` belongs to that.
        (">a\n>b\n", 1, ">- a\n>   b\n"),
        ("-\n", 1, "- - \n"),
        ("```\na\n\nb\n```\n", 0, "- ```\n  a\n\n  b\n  ```\n"),
        ("    a\n\n    b\n", 0, "-     a\n\n      b\n"),
        // A tab is as wide as its place on the line says.
        ("\ta\n\tb\n", 0, "-     a\n      b\n"),
    ] {
        for ending in ENDINGS {
            let [before, after] = [before, after].map(|text| normalize(text, ending));
            assert_eq!(with_level(&before, at, "- ", "  "), after, "{before:?}");
        }
    }
}

#[test]
fn a_new_quote_goes_on_through_blank_lines() {
    quotes(0, "a\n\nb\n", "> a\n>\n> b\n");
    quotes(0, "```\na\n\nb\n```\n", "> ```\n> a\n>\n> b\n> ```\n");
    quotes(0, "- a\n\n  b\n", "> - a\n>\n>   b\n");
    quotes(0, "- a\nb\n", "> - a\n> b\n");
    // Blank lines of an item can be without its indent.
    quotes(1, "- a\n\n  b\n", "- > a\n  >\n  > b\n");
    quotes(1, "- a\n  \n  b\n", "- > a\n  >\n  > b\n");
    quotes(1, "> a\n>\n> b\n", "> > a\n> >\n> > b\n");
}

#[test]
fn spaces_on_a_blank_line_of_code_stay_in_a_new_quote() {
    quotes(0, "```\na\n  \n```\n", "> ```\n> a\n>   \n> ```\n");
}

#[test]
fn a_tab_after_a_marker_that_moves_stays_as_wide() {
    quotes(
        0,
        "-\ta\n\n    ```\n    b\n    ```\n",
        "> -   a\n>\n>     ```\n>     b\n>     ```\n",
    );
    // Where the tab stops are the same, it stays.
    let text = with_level("-\ta\n\tb\n", 0, "10. ", "    ");
    assert_eq!(text, "10. -\ta\n    \tb\n");
    let text = with_other("- -\ta\n\n      b\n", 0, 1, "1. ", "   ");
    assert_eq!(text, "1. - a\n\n       b\n");
    let text = with_other("- a\n  -\tb\n\n    c\n", 0, 1, "1. ", "   ");
    assert_eq!(text, "1. a\n   - b\n\n     c\n");
}

#[test]
fn a_tab_before_a_marker_that_changes_stays() {
    let text = with_other(">\t- a\n>\t  b\n", 1, 1, "  1. ", "     ");
    assert_eq!(text, ">\t1. a\n>\t   b\n");
    let text = with_other("1.\ta\n\n\tb\n", 0, 1, "2.\t", "    ");
    assert_eq!(text, "2.\ta\n\n\tb\n");
}

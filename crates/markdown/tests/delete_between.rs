//! Deleting what is selected over several blocks.

#[path = "common/bare.rs"]
mod bare;
mod common;
#[path = "common/cuts.rs"]
mod cuts;
#[path = "common/math.rs"]
mod math;
#[path = "common/shown.rs"]
mod reading;

use common::{files, nested, nested_with};
use cuts::{NONE, places, plain, wrong_around};
use math::with_math;
use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::delete_between;
use nagira_markdown::{Piece, split};
use proptest::prelude::*;

/// What deleting the text between `«` and `»` gives, with `|` at the caret.
fn deleted(marked: &str) -> String {
    let start = marked.find('«').expect("a start");
    let text = marked.replacen('«', "", 1);
    let end = text.find('»').expect("an end");
    let text = text.replacen('»', "", 1);
    let range = ByteRange::new(start as u32, end as u32);
    let edited = delete_between(&text, dominant(&text), &split(&text), range).expect("an edit");
    let mut after = edited.made.apply(&text).expect("a place in the text");
    after.insert(edited.caret as usize, '|');
    after
}

fn check(cases: &[(&str, &str)]) {
    for (marked, expected) in cases {
        assert_eq!(deleted(marked), *expected, "{marked:?}");
        let marked = marked.replace('\n', "\r\n");
        assert_eq!(
            deleted(&marked),
            expected.replace('\n', "\r\n"),
            "{marked:?}"
        );
    }
}

#[test]
fn text_below_code_by_indent_stays_below_it() {
    check(&[
        ("«    c\n\n# a»\n  z\n", "|\n\n  z\n"),
        ("    b«\n    c\n\n# a»\n  z\n", "    b|\n  z\n"),
        ("    b\n    «c\n\n# a»\n  z\n", "    b\n    |\n  z\n"),
        ("    b«\n\n# a»\n# z\n", "    b|\n# z\n"),
    ]);
}

#[test]
fn text_below_code_by_indent_gets_no_blank_line_that_it_does_not_need() {
    check(&[
        ("    b\n«# a\n\nz»y\n", "    b\n|y\n"),
        ("    b«c\n# a\nz»y\n", "    b|\ny\n"),
        ("    b«c\n# a»\nz\n", "    b|\nz\n"),
        ("\tb\n«***\nz»y\n", "\tb\n|y\n"),
        (">     b\n> «# a\n> z»y\n", ">     b\n> |y\n"),
        ("- x\n\n      b\n  «# a\n  z»y\n", "- x\n\n      b\n  |y\n"),
        // The code starts right after the marker.
        ("x\n\n-     b\n  «# a\n  z»y\n", "x\n\n-     b\n  |y\n"),
        ("> -     b«c\n>   # a»\n>   z\n", "> -     b|\n>   z\n"),
    ]);
}

#[test]
fn a_list_below_the_text_of_an_item_that_goes_stays_one() {
    check(&[
        ("a«\n- »b\n\n  c\n5. d\n", "a|b\n\nc\n\n5. d\n"),
        (
            "> a«\n> - »b\n>\n>   c\n> 5. d\n",
            "> a|b\n>\n> c\n>\n> 5. d\n",
        ),
        ("a«\n- »b\n\n  c\n- d\n", "a|b\n\nc\n- d\n"),
        ("a«\n- »b\n\n  c\n\n5. d\n", "a|b\n\nc\n\n5. d\n"),
        ("- a«\n- »b\n\n  c\n5. d\n", "- a|b\n\n  c\n5. d\n"),
        ("- a«\n- »b\n\n  c\n- d\n", "- a|b\n\n  c\n- d\n"),
    ]);
}

#[test]
fn a_box_goes_when_a_list_or_quote_takes_the_place_of_its_text() {
    check(&[
        ("- [x] «\n  1. »b\n", "- 1. |b\n"),
        ("- [x] «a\n\n  > »b\n", "- > |b\n"),
        ("- [x] «\n  - [ ] »b\n", "- - [ ] |b\n"),
        ("- [x] «a\n\n  »b\n", "- [x] |b\n"),
    ]);
}

#[test]
fn a_line_break_above_the_selection_stays_another_one() {
    // Together, the lone CR and the LF of a new blank line would be one line break.
    assert_eq!(deleted("a\nb\r«***\n\nc»"), "a\nb\r\r\n|");
    assert_eq!(deleted("a\nb\n«***\n\nc»"), "a\nb\n\n|");
}

#[test]
fn text_joins_and_the_first_block_keeps_its_type() {
    check(&[
        ("on«e\n\nt»wo\n", "on|wo\n"),
        ("one «two\n\nthree» four\n", "one | four\n"),
        ("# O«ne\n\nt»wo\n\nthree\n", "# O|wo\n\nthree\n"),
        ("on«e\n\n---\n\n| a |\n|---|\n\n# T»wo\n", "on|wo\n"),
        ("Ti«tle\n===\n\nt»wo\n", "Ti|wo\n===\n"),
        ("on«e\n\nTi»tle\n===\n", "on|tle\n"),
        ("a **b«c** d\n\n*e»f*\n", "a **b|***f*\n"),
        ("one«\n\n»two\n", "one|two\n"),
        ("> on«e\n\nt»wo\nthree\n", "> on|wo\n> three\n"),
        ("on«e\n\n> t»wo\n> three\n", "on|wo\nthree\n"),
    ]);
}

#[test]
fn text_that_becomes_a_formula_stays() {
    check(&[("It is $5« or\n\nso» 6$ now", "It is $5| 6$ now")]);
}

#[test]
fn of_a_whole_document_only_its_last_line_break_stays() {
    check(&[
        ("«one\n\ntwo»\n", "|\n"),
        ("\n# «one\n\n- two»\n\n\n", "|\n"),
        ("«one\n\n---»", "|"),
    ]);
}

#[test]
fn a_first_block_that_is_selected_whole_goes() {
    check(&[
        ("# «One\n\nt»wo\n", "|wo\n"),
        ("«one\n\n# T»wo\n", "# |wo\n"),
        ("a\n# «One\n\nt»wo\n", "a\n\n|wo\n"),
        ("- «one\n\nt»wo\n", "|wo\n"),
        ("«one\n\n- t»wo\n- three\n", "- |wo\n- three\n"),
        ("- «one\n- t»wo\n- three\n", "- |wo\n- three\n"),
        ("+ «a\n\n    »b\n  # c\n", "+ |b\n  # c\n"),
        ("+ «a\n   > »b\n  c\n", "+ > |b\n  c\n"),
        ("-   «a\n     - b»c\n    - d\n", "-   -  |c\n    - d\n"),
        (
            "- «one\n- two\n\n  # T»hree\n\n  four\n",
            "- # |hree\n\n  four\n",
        ),
    ]);
}

#[test]
fn a_last_block_that_is_selected_whole_goes() {
    check(&[
        ("on«e\n\n# Two»\n\nthree\n", "on|\n\nthree\n"),
        ("- on«e\n- two»\n- three\n", "- on|\n- three\n"),
        ("1. on«e\n2. two»\n3. three\n", "1. on|\n3. three\n"),
        ("on«e\n\n---»\n\ntwo\n", "on|\n\ntwo\n"),
    ]);
}

#[test]
fn a_blank_line_comes_only_where_blocks_would_join() {
    check(&[
        ("a\n***\n\n«---\n\nb»c\n", "a\n***\n\n|c\n"),
        ("a\n«***\n\n---»\n\nb\n", "a\n\n|\n\nb\n"),
        ("on«e\n\n# two»\n    # three\n", "on|\n\n    # three\n"),
        (
            "-    > «a\n\n          b»\n    # c\n",
            "-    > |\n\n    # c\n",
        ),
        ("> on«e\n\nt»wo\n> three\n", "> on|wo\n\n> three\n"),
        ("on«e\n\n# two»\nthree\n", "on|\n\nthree\n"),
        ("# on«e\n\ntwo\n\n# three»\nfour\n", "# on|\nfour\n"),
    ]);
}

#[test]
fn open_code_does_not_take_what_is_below() {
    check(&[
        (
            "a«x\n\n- b»\n\n  ```\n  c\n\nd\n",
            "a|\n\n```\nc\n\n```\nd\n",
        ),
        (
            "a«x\n\n> b»\n>\n> ```\n> c\n\nd\n",
            "a|\n\n> ```\n> c\n\nd\n",
        ),
        ("- ```\n  a«b\n- c»\n\n  d\n", "- ```\n  a|\n  ```\n\n  d\n"),
    ]);
}

#[test]
fn text_below_a_rule_that_goes_stays_a_block() {
    check(&[
        ("«***»\na\n", "|\n\na\n"),
        ("b\n\n«***»\na\n", "b\n\n|\n\na\n"),
        ("***\n«b\n\nc»a\n", "***\n|a\n"),
    ]);
}

#[test]
fn open_code_in_a_quote_does_not_take_the_next_quote() {
    check(&[
        ("> ```\n«a\n> ```\n> b»c\n", "> ```\n\n> ```\n> |c\n"),
        ("> ```\n> a\n«b\n> c»d\n", "> ```\n> a\n\n> |d\n"),
        (
            "> ```\n> a\n> ```\n«b\n\n> c»d\n",
            "> ```\n> a\n> ```\n> |d\n",
        ),
        ("> ```\n> a«a\nb\n\n> c»d\n", "> ```\n> a|\n\n> d\n"),
    ]);
}

#[test]
fn the_caret_stays_on_its_line_of_open_code() {
    check(&[
        ("- ```\n  a«b\n\nc»d\n", "- ```\n  a|\n\nd\n"),
        ("- ```\n  a«b\n\nc»\n", "- ```\n  a|\n\n"),
        ("- ```\n  a«b\n\nc»\n\nd\n", "- ```\n  a|\n\n\nd\n"),
        ("- ```\n  a\n  «b\n\nc»d\n", "- ```\n  a\n  |\n\nd\n"),
        (
            "- ```\n  a«b\n\n```\nc»d\n```\n",
            "- ```\n  a|\n\n```\nd\n```\n",
        ),
    ]);
}

#[test]
fn a_lone_cr_and_an_lf_that_meet_stay_two_line_breaks() {
    for (marked, after) in [
        ("- ```\n  a«b\r\r\nc»\n", "- ```\n  a|\r\n\n"),
        ("a«a\n\nb»c\n---\rd\n", "a|c\r\n\nd\n"),
        ("> b\n> a«a\n\n- x»\r> c\n", "> b\n> a|\r\n\n> c\n"),
        ("```\ra\r«\rb\n```\r\rc»\n", "```\ra\r\n|\n```\n"),
        ("a\r\r«***»\n\nb", "a\r\r|\r\n\nb"),
        ("```\na«b\n```\r---\nc»d\n", "```\na|\n```\rd\n"),
    ] {
        assert_eq!(deleted(marked), after, "from {marked:?}");
    }
}

#[test]
fn what_is_below_stays_what_it_is() {
    check(&[
        ("- a«x\n- b»y\n\n  c\n", "- a|y\n\n  c\n"),
        ("- a«x\n- b»y\n  - c\n", "- a|y\n  - c\n"),
        ("a«x\n\n- b»y\n\n  c\n", "a|y\n\nc\n"),
        ("a«x\n\n> b»y\n>\n> c\n", "a|y\n\n> c\n"),
        ("a«x\n\n>b»\n>\n>1.\n>    c\n", "a|\n\n>1.\n>    c\n"),
        ("> a«x\n\n> b»y\n>\n> c\n", "> a|y\n>\n> c\n"),
        ("1.\n   > «a»\n   >\n   b\n", "1.\n   > |\n   >\n   b\n"),
        ("-   a«x\n- b»y\n\n  \tc\n", "-   a|y\n\n      c\n"),
        ("1. a«x\n2. b»y\n3. c\n", "1. a|y\n3. c\n"),
        ("- a\n  - b«x\n- c»y\n  - d\n", "- a\n  - b|y\n  - d\n"),
        ("10. a«x\n- b»y\n\n  c\n", "10. a|y\n\n    c\n"),
        ("a«x\n\n1. b»y\n2. c\n", "a|y\n\n2. c\n"),
        (
            "a«x\n\n> b»y\n>\n> ```\n> c\n>\n> d\n> ```\n",
            "a|y\n\n> ```\n> c\n>\n> d\n> ```\n",
        ),
    ]);
}

#[test]
fn code_keeps_what_is_left_of_it() {
    check(&[
        ("123. «a\n\n      > »\tco\n", "123. >     |co\n"),
        ("-       «co\n\n    1. »a\n", "- 1.   |a\n"),
        ("on«e\n\n-\t\t»co\n", "on|\n\n-\t  co\n"),
        (
            "on«e\n\n```rs\nco»de\nmore\n```\n",
            "on|\n\n```rs\nde\nmore\n```\n",
        ),
        (
            "```rs\ncode\nmo«re\n```\n\nt»wo\n",
            "```rs\ncode\nmo|\n```\n\nwo\n",
        ),
        (
            "```\na«b\n```\n\ntwo\n\n~~~\nc»d\n~~~\n",
            "```\na|\n```\n\n~~~\nd\n~~~\n",
        ),
        ("```\n«ab\n```\n\nt»wo\n", "|wo\n"),
        ("on«e\n\n```\ncode»\n```\n\ntwo\n", "on|\n\ntwo\n"),
        (
            "> on«e\n>\n> ```\n> co»de\n> ```\n",
            "> on|\n>\n> ```\n> de\n> ```\n",
        ),
        (
            "on«e\n\n- two\n\n  ```\n  co»de\n  ```\n",
            "on|\n\n- ```\n  de\n  ```\n",
        ),
        ("> on«e\n>\n>     co\n>     »de\n", "> on|\n>\n>     de\n"),
    ]);
}

#[test]
fn everything_selected_leaves_nothing_or_an_empty_block() {
    check(&[
        ("# «One\n\n- two\n\nthree»\n", "|\n"),
        ("# «One\n\ntwo»\n\nthree\n", "# |\n\nthree\n"),
        ("zero\n\n- «one\n- two»\n", "zero\n\n- |\n"),
        ("-     «a\n\nb»\n\n  two\n", "- |\n  two\n"),
        ("a\n<!-- «b -->\nc»\n\nd\n", "a\n<!-- |\n\nd\n"),
        ("a\n«<!-- b -->\nc»\n\nd\n", "a\n\n|\n\nd\n"),
        ("-«\n  - one»\n\n  two\n", "- |\n  two\n"),
        ("zero\n\n«one\n\ntwo»\n\nthree\n", "zero\n\n|\n\nthree\n"),
        ("zero\n\n«---\n\n---»\n\nthree\n", "zero\n\n|\n\nthree\n"),
    ]);
}

/// What is wrong after what is between two places is deleted. `None` if nothing is, or nothing was.
fn wrong(text: &str, from: usize, to: usize) -> Option<String> {
    let before = split(text);
    let places = places(text, &before);
    if places.is_empty() {
        return None;
    }
    let (from, to) = (places[from % places.len()], places[to % places.len()]);
    let range = ByteRange::new(from.min(to), from.max(to));
    let edited = delete_between(text, dominant(text), &before, range)?;
    // Inside one block it is `delete`, which has tests of its own.
    let is_one = |piece: &Piece| piece.range.start <= range.start && range.end <= piece.content.end;
    if before.pieces.iter().any(is_one) {
        return None;
    }
    let after = edited.made.apply(text)?;
    if !after.is_char_boundary(edited.caret as usize) {
        return Some(format!("no place for the caret in {after:?}"));
    }
    wrong_around(text, &before, range, "", &after)
}

#[test]
fn a_line_break_of_one_byte_stays_out_of_the_edit_below_it() {
    let text = "a\r\r- [ ]\rbc\r";
    let edited = delete_between(text, dominant(text), &split(text), ByteRange::new(0, 10));
    let made = edited.expect("an edit").made.apply(text);
    assert_eq!(made.as_deref(), Some("- [ ]\rc\r"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    #[test]
    fn deleting_keeps_all_the_rest(text in nested_with(NONE), from in 0..5000_usize, to in 0..5000_usize) {
        let text = plain(&text);
        prop_assert_eq!(wrong(&text, from, to), None);
        prop_assert_eq!(wrong(&with_math(&text), from, to), None);
    }

    #[test]
    fn any_document_can_be_cut_anywhere(text in nested(), from in 0..5000_usize, to in 0..5000_usize) {
        // The caret is never inside a CRLF.
        let place = |at: usize| {
            let at = text.floor_char_boundary(at % (text.len() + 1));
            at - usize::from(text[..at].ends_with('\r') && text[at..].starts_with('\n'))
        };
        let (from, to) = (place(from), place(to));
        let range = ByteRange::new(from.min(to) as u32, from.max(to) as u32);
        if let Some(edited) = delete_between(&text, dominant(&text), &split(&text), range) {
            let after = edited.made.apply(&text);
            prop_assert!(after.is_some_and(|after| after.is_char_boundary(edited.caret as usize)), "{range:?} {edited:?}");
        }
    }
}
#[test]
fn deleting_in_the_fixtures_keeps_all_the_rest() {
    for (name, text) in files() {
        let places = places(&text, &split(&text)).len();
        let is_long = text.len() > 100_000;
        let count = if is_long { 3 } else { 40 };
        for from in (0..places).step_by(places / count + 1) {
            for length in if is_long { vec![700] } else { vec![1, 9, 60] } {
                assert_eq!(wrong(&text, from, from + length), None, "{name}");
            }
        }
    }
}

#[test]
fn code_that_starts_with_a_blank_line_stays_in_its_item() {
    check(&[
        ("- «b\n  ```\n\n  c»d\n  e\n", "- ```\n  |d\n  e\n"),
        ("- «b\n  ```\n\n  c»d\n  ```\n", "- ```\n  |d\n  ```\n"),
        ("- > «b\n  ```\n\n  c»d\n", "- ```\n  |d\n"),
        ("> - «b\n>   ```\n>\n>   c»d\n", "> - ```\n>   |d\n"),
        ("a«a\n\n- b\n\n  ```\n\n  c»d\n", "a|\n\n- ```\n  d\n"),
        ("- «b\n  ```\n\n  c»\n  e\n", "- ```\n|\n  e\n"),
    ]);
}

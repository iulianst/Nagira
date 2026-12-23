//! Deleting what is selected over several blocks.

mod common;
#[path = "common/shown.rs"]
mod reading;

use common::{files, nested, nested_with};
use nagira_core::ByteRange;
use nagira_core::newline::dominant;
use nagira_markdown::edit::delete_between;
use nagira_markdown::{Level, Piece, PieceKind, Split, split};
use proptest::prelude::*;
use reading::{has_bare_line, letters, shown, words};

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

/// The places where the caret can be: the ends and the letters of each text, and the ends of what has none.
fn places(text: &str, split: &Split) -> Vec<u32> {
    let mut places = Vec::new();
    for piece in &split.pieces {
        if matches!(piece.kind, PieceKind::Table | PieceKind::Rule) {
            let block = &text[piece.range.start as usize..piece.range.end as usize];
            let end = piece.range.start as usize
                + block.trim_end_matches(['\r', '\n', ' ', '>', '\t']).len();
            places.extend([piece.range.start, end as u32]);
            continue;
        }
        let content = piece.content;
        let inside = (content.start..=content.end).filter(|&at| {
            if !text.is_char_boundary(at as usize) {
                return false;
            }
            let before = text[..at as usize].chars().next_back();
            let after = text[at as usize..].chars().next();
            let is_letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            at == content.start || at == content.end || is_letter(before) || is_letter(after)
        });
        places.extend(inside);
    }
    places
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
    let made = &edited.made;
    let after_text = made.apply(text)?;
    let after = split(&after_text);
    let selected = &text[range.start as usize..range.end as usize];
    let say = |what: &str| format!("{what}: {after_text:?} from {text:?} without {selected:?}");
    if !after_text.is_char_boundary(edited.caret as usize) {
        return Some(say("no place for the caret"));
    }
    let first = before
        .pieces
        .iter()
        .find(|piece| range.start < piece.range.end);
    if first.is_some_and(|first| !after_text.starts_with(&text[..first.range.start as usize])) {
        return Some(say("changed above"));
    }
    let odd = ["]: ", "<", "open", "===", "```>", "|", "~~~ b", "~~~ rs"];
    if odd.iter().any(|odd| text.contains(odd))
        || has_text_below_marker(text, &before)
        || has_number_in_text(text, &before)
        || before.pieces.iter().any(has_wide_marker)
        || is_code_after_item(text, &before, range)
        || before.pieces.iter().any(|piece| has_bare_line(text, piece))
    {
        return None;
    }
    // A block that starts where the selection ends joins what is above.
    let below = before
        .pieces
        .partition_point(|piece| piece.range.start <= range.end);
    let is_indented = |piece: &Piece| piece.kind == PieceKind::Code(None);
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    let is_joined = |piece: &Piece| is_indented(piece) || piece.levels.iter().any(is_item);
    let is_above = |piece: &&Piece| piece.range.start <= range.start;
    let above = before.pieces.iter().filter(is_above).rev().take(2);
    if before.pieces.get(below).is_some_and(is_indented) && above.into_iter().any(is_joined) {
        // With nothing between them, two blocks of code by indent are one, and below an item the indent is
        // that of the item.
        return None;
    }
    let all = |text: &str| ByteRange::new(0, text.len() as u32);
    let expected = [
        letters(text, &before, ByteRange::new(0, range.start)),
        letters(text, &before, ByteRange::new(range.end, all(text).end)),
    ]
    .concat();
    let found = letters(&after_text, &after, all(&after_text));
    if found != expected {
        return Some(say(&format!("{found:?} not {expected:?}")));
    }
    let blocks = |text: &str, split: &Split, pieces: &[Piece]| -> Vec<_> {
        let has_text = |piece: &&Piece| piece.kind != PieceKind::Empty;
        let block = |piece: &Piece| {
            let kind = std::mem::discriminant(&piece.kind);
            (kind, words(&shown(text, split, piece)))
        };
        pieces.iter().filter(has_text).map(block).collect()
    };
    let expected = blocks(text, &before, &before.pieces[below..]);
    let found = blocks(&after_text, &after, &after.pieces);
    (!found.ends_with(&expected)).then(|| say(&format!("{found:?} not {expected:?}")))
}

/// Known issue 32: an item with its text on the line below its marker ends there without the text.
fn has_text_below_marker(text: &str, split: &Split) -> bool {
    split.pieces.iter().any(|piece| {
        let before = &text[piece.range.start as usize..piece.content.start as usize];
        let is_bare = |line: &str| line.trim_end().ends_with(['-', '*', '+', '.', ')']);
        before
            .split_inclusive(['\r', '\n'])
            .rev()
            .skip(1)
            .any(is_bare)
    })
}

/// Whether byte `range.end` is in code by indent that comes right below an item without `range`. The indent of
/// the code can then be that of the item.
fn is_code_after_item(text: &str, split: &Split, range: ByteRange) -> bool {
    let place = split
        .pieces
        .partition_point(|piece| piece.range.end <= range.end);
    let is_item = |level: &Level| matches!(level, Level::Item(_));
    let mut above = split
        .pieces
        .iter()
        .filter(|piece| piece.range.start <= range.start);
    split
        .pieces
        .get(place)
        .is_some_and(|piece| piece.kind == PieceKind::Code(None))
        && (above.any(|piece| piece.levels.iter().any(is_item))
            || text[range.end as usize..].starts_with([' ', '\t', '\r', '\n']))
}

/// Known issue 33: an item in another with more than four spaces around its marker, or before code.
fn has_wide_marker(piece: &Piece) -> bool {
    piece.levels.iter().skip(1).any(|level| match level {
        Level::Item(item) => {
            let sign = item.number.map_or(1, |number| number.to_string().len() + 1);
            let is_code = item.starts && piece.kind == PieceKind::Code(None);
            item.width > sign + if is_code { 1 } else { 4 }
        }
        Level::Quote => false,
    })
}

/// Whether a line of text starts with a number that is a marker once the text above it is gone.
fn has_number_in_text(text: &str, split: &Split) -> bool {
    split.pieces.iter().any(|piece| {
        let block = &text[piece.content.start as usize..piece.content.end as usize];
        let lines = block.split(['\r', '\n']).skip(1);
        let is_number = |line: &str| {
            let line = line.trim_start_matches([' ', '\t', '>']);
            let word = line.trim_start_matches(|c: char| c.is_ascii_digit());
            word.len() < line.len() && word.starts_with('.')
        };
        piece.kind == PieceKind::Paragraph && lines.into_iter().any(is_number)
    })
}

/// `text` without what is a marker or a letter depending on what is before it: boxes, and a star that a
/// cut can leave at the start of a line.
fn plain(text: &str) -> String {
    let text = text.replace("[x]", "k").replace("[ ]", "m");
    text.replace("\\*q*", "q")
}

/// No line is as far down as this, so none is without its markers.
const NONE: std::ops::Range<usize> = 1000..1001;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    #[test]
    fn deleting_keeps_all_the_rest(text in nested_with(NONE), from in 0..5000_usize, to in 0..5000_usize) {
        let text = plain(&text);
        prop_assert_eq!(wrong(&text, from, to), None);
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

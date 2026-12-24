//! Numbering lists again.

use nagira_core::newline::{LineEnding, dominant};
use nagira_core::{ByteRange, Replacement};
use nagira_markdown::edit::{
    Shifted, can_continue, can_restart, continue_numbers, restart_numbers,
};
use nagira_markdown::{Level, Piece, PieceKind, Split, split};
use proptest::prelude::*;

use crate::command::{changes, marked, stays};
use crate::common::{files, nested};
use crate::shown::{shown, words};

fn restart(text: &str, ending: LineEnding, split: &Split, range: ByteRange) -> Option<Shifted> {
    let shifted = restart_numbers(text, ending, split, range.end, range);
    assert!(
        shifted.is_none() || can_restart(text, split, range.end),
        "{text:?}"
    );
    shifted
}

fn go_on(text: &str, ending: LineEnding, split: &Split, range: ByteRange) -> Option<Shifted> {
    let shifted = continue_numbers(text, ending, split, range.end, range);
    assert!(
        shifted.is_none() || can_continue(text, split, range.end),
        "{text:?}"
    );
    shifted
}

fn restarts(before: &str, after: &str) {
    changes("restart", restart, before, after);
}

fn continues(before: &str, after: &str) {
    changes("continue", go_on, before, after);
}

#[test]
fn a_list_starts_at_one_again() {
    restarts("3. a\n4. «»b\n5. c\n", "1. a\n2. «»b\n3. c\n");
    restarts("3) «»a\n4) b\n\nc\n", "1) «»a\n2) b\n\nc\n");
    restarts("0. «»a\n1. b\n", "1. «»a\n2. b\n");
    restarts("5. a\n\n   «»b\n\n6. c\n", "1. a\n\n   «»b\n\n2. c\n");
    restarts("> 3. «»a\n> 4. b\n", "> 1. «»a\n> 2. b\n");
    restarts("3. > «»a\n4. b\n", "1. > «»a\n2. b\n");
    restarts("3. [ ] «»a\n4. [x] b\n", "1. [ ] «»a\n2. [x] b\n");
    restarts("3.\n4. «»b\n", "1.\n2. «»b\n");
    restarts("3. ```\n   «»a\n   ```\n", "1. ```\n   «»a\n   ```\n");
}

#[test]
fn a_selection_stays() {
    restarts("7) «a\n8) b»\n", "1) «a\n2) b»\n");
    restarts("99. a\n100. «b\n\n     c»\n", "1. a\n2. «b\n\n   c»\n");
    continues("1. a\n\nb\n\n1. «c\n1. d»\n", "1. a\n\nb\n\n2. «c\n3. d»\n");
    // The list is that of the caret, which can be at either end.
    let text = "7. a\n\nb\n\n8. c\n";
    let all = ByteRange::new(3, 12);
    for (caret, after) in [(3, "1. a\n\nb\n\n8. c\n"), (12, "7. a\n\nb\n\n1. c\n")] {
        let shifted = restart_numbers(text, LineEnding::Lf, &split(text), caret, all);
        let shifted = shifted.expect("a list");
        assert_eq!(shifted.range, all);
        assert_eq!(shifted.edited.made.apply(text).as_deref(), Some(after));
    }
}

#[test]
fn numbers_are_counted_up() {
    restarts("1. «»a\n1. b\n1. c\n", "1. «»a\n2. b\n3. c\n");
    restarts("1. «»a\n5. b\n3. c\n", "1. «»a\n2. b\n3. c\n");
    // A number that is right stays as it is written.
    restarts("001. «»a\n7. b\n", "001. «»a\n2. b\n");
}

#[test]
fn what_is_nested_stays_in_its_item() {
    let list = |first: u32| {
        let item = |number: u32| {
            let indent = " ".repeat(number.to_string().len() + 2);
            format!("{number}. a\n{indent}- b\n\n{indent}      c\n")
        };
        [item(first), item(first + 1), item(first + 2)].concat()
    };
    let (before, after) = (["«»", &list(98)].concat(), ["«»", &list(1)].concat());
    restarts(
        &before.replacen("«»98. ", "98. «»", 1),
        &after.replacen("«»1. ", "1. «»", 1),
    );
    continues(
        "8. x\n\ny\n\n1. «»a\n   - b\n2. c\n   - d\n",
        "8. x\n\ny\n\n9. «»a\n   - b\n10. c\n    - d\n",
    );
    // A line of a paragraph that is not in line with it stays so.
    restarts("10. «»a\nb\n", "1. «»a\nb\n");
    // The gap of a tab gets shorter instead.
    continues(
        "8. x\n\ny\n\n1.\t«»a\n\n\tb\n2.\tc\n\n\td\n",
        "8. x\n\ny\n\n9.\t«»a\n\n\tb\n10.\tc\n\n\td\n",
    );
}

#[test]
fn only_the_list_at_the_level_of_the_caret() {
    restarts("3. a\n\n   5. «»b\n4. c\n", "3. a\n\n   1. «»b\n4. c\n");
    restarts("3. «»a\n\n   5. b\n4. c\n", "1. «»a\n\n   5. b\n2. c\n");
    restarts("- 3. «»a\n  4. b\n- 5. c\n", "- 1. «»a\n  2. b\n- 5. c\n");
    // Another sign, or something between, makes another list.
    restarts("3. a\n4) «»b\n", "3. a\n1) «»b\n");
    restarts("3. a\n\nb\n\n4. «»c\n", "3. a\n\nb\n\n1. «»c\n");
    restarts("> 3. a\n\n> 4. «»b\n", "> 3. a\n\n> 1. «»b\n");
}

#[test]
fn it_goes_on_after_the_list_before() {
    continues(
        "1. a\n2. b\n\nc\n\n1. «»d\n2. e\n",
        "1. a\n2. b\n\nc\n\n3. «»d\n4. e\n",
    );
    // It counts from the number that shows.
    continues(
        "1. a\n1. b\n1. c\n\nd\n\n1. «»e\n",
        "1. a\n1. b\n1. c\n\nd\n\n4. «»e\n",
    );
    continues("1. a\n1) «»b\n", "1. a\n2) «»b\n");
}

#[test]
fn the_list_before_is_at_the_same_level() {
    continues(
        "1. a\n\n- b\n\nc\n\n1. «»d\n",
        "1. a\n\n- b\n\nc\n\n2. «»d\n",
    );
    continues("- 4. a\n\n  b\n\n  1. «»c\n", "- 4. a\n\n  b\n\n  5. «»c\n");
    for text in [
        "1. «»a\n",
        "- 1. a\n- 1. «»b\n",
        "> 1. a\n\n1. «»b\n",
        "> 1. a\n\n> 1. «»b\n",
        "- 1. a\n\nb\n\n1. «»c\n",
    ] {
        stays("continue", go_on, text);
        let caret = text.find('«').expect("a caret");
        let text = text.replace("«»", "");
        assert!(
            !can_continue(&text, &split(&text), caret as u32),
            "{text:?}"
        );
    }
}

#[test]
fn a_list_under_text_gets_a_blank_line() {
    continues("1. a\n\nb\n1. «»c\n2. d\n", "1. a\n\nb\n\n2. «»c\n3. d\n");
    continues(
        "> 1. a\n>\n> b\n> 1. «»c\n",
        "> 1. a\n>\n> b\n>\n> 2. «»c\n",
    );
}

#[test]
fn nothing_to_do() {
    for text in [
        "1. «»a\n2. b\n",
        "- «»a\n",
        "«»a\n",
        "1. a\n   - «»b\n",
        "«»",
    ] {
        stays("restart", restart, text);
        let caret = text.find('«').expect("a caret");
        let text = text.replace("«»", "");
        assert!(!can_restart(&text, &split(&text), caret as u32), "{text:?}");
    }
}

#[test]
fn numbers_end_at_nine_digits() {
    continues(
        "999999997. a\n\nb\n\n1. «»c\n2. d\n",
        "999999997. a\n\nb\n\n999999998. «»c\n999999999. d\n",
    );
    let text = "999999997. a\n\nb\n\n1. «»c\n2. d\n3. e\n";
    stays("continue", go_on, text);
    let caret = text.find('«').expect("a caret") as u32;
    let text = text.replace("«»", "");
    assert!(!can_continue(&text, &split(&text), caret));
}

/// The text without the digits and spaces.
fn kept(text: &str) -> String {
    let is_kept = |char: &char| !char.is_whitespace() && !char.is_ascii_digit() && *char != '>';
    text.chars().filter(is_kept).collect()
}

/// The kinds, levels and words of the blocks, without the numbers of the items.
fn blocks(text: &str, split: &Split) -> Vec<(PieceKind, Vec<Option<bool>>, String)> {
    let level = |level: &Level| match level {
        Level::Quote => None,
        Level::Item(item) => Some(item.number.is_some()),
    };
    let pieces = split.pieces.iter();
    pieces
        .map(|piece| {
            let levels = piece.levels.iter().map(level).collect();
            (piece.kind, levels, words(&shown(text, split, piece)))
        })
        .collect()
}

type Command = fn(&str, LineEnding, &Split, ByteRange) -> Option<Shifted>;

fn problem(command: Command, text: &str, split: &Split, caret: u32) -> Option<String> {
    let caret = ByteRange::new(caret, caret);
    let shifted = command(text, dominant(text), split, caret)?;
    let made: &Replacement = &shifted.edited.made;
    let Some(after) = made.apply(text) else {
        return Some(format!("the range does not fit in {text:?}"));
    };
    let mut pieces = split.clone();
    pieces.update(&after, made);
    let what = if after == text {
        "nothing changes"
    } else if pieces != nagira_markdown::split(&after) {
        "other pieces"
    } else if pieces.definitions != split.definitions {
        "other definitions"
    } else if kept(text) != kept(&after) {
        "other text"
    } else if blocks(text, split) != blocks(&after, &pieces) {
        "other blocks"
    } else if command(&after, dominant(text), &pieces, shifted.range).is_some() {
        "it changes something again"
    } else {
        return None;
    };
    let (before, after) = (marked(text, caret), marked(&after, shifted.range));
    Some(format!("{what}\n{before:?}\n{after:?}"))
}

#[test]
fn files_keep_their_text() {
    for (name, text) in files() {
        let split = split(&text);
        let is_numbered = |piece: &&Piece| {
            let levels = piece.levels.iter();
            levels
                .rev()
                .any(|level| matches!(level, Level::Item(item) if item.number.is_some()))
        };
        let pieces: Vec<&Piece> = split.pieces.iter().filter(is_numbered).collect();
        for piece in pieces.iter().step_by(pieces.len() / 20 + 1) {
            for command in [restart, go_on] {
                let caret = piece.content.start;
                assert_eq!(problem(command, &text, &split, caret), None, "{name}");
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn a_nested_document_keeps_its_text(text in nested()) {
        let split = split(&text);
        for piece in &split.pieces {
            for command in [restart, go_on] {
                prop_assert_eq!(problem(command, &text, &split, piece.content.start), None);
            }
        }
    }
}

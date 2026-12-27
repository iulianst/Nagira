//! What is read before the lines of a block.

use nagira_core::newline::LineEnding;

use crate::edit::Spot;
use crate::edit::signs::above;
use crate::pieces::split;

/// What goes before the last block of `text`.
fn last(text: &str) -> String {
    let split = split(text);
    above(Spot {
        text,
        ending: LineEnding::Lf,
        split: &split,
        piece: split.pieces.len() - 1,
    })
}

#[test]
fn the_block_right_above_is_read_too() {
    assert_eq!(last("a"), "\n");
    assert_eq!(last("a\n\nb"), "\n");
    assert_eq!(last("# h\n[a]: u\nb"), "\n[a]: u\n");
    assert_eq!(last("<b>\n\nb"), "\n");
    assert_eq!(last("> [a]: u\n> b"), "> x\n>\n> [a]: u\n");
    assert_eq!(last("- [a]: u\n  b"), "\n- [a]: u\n");
    assert_eq!(last("- c\n\n  [a]: u\n  b"), "- x\n\n  [a]: u\n");
    assert_eq!(last("[a]:\n    >\n<e>"), "\n[a]:\n    >\n");
    assert_eq!(last("---\nk: v\n---\nb"), "\n");
}

#[test]
fn a_block_that_depends_on_the_one_above_it_has_that_too() {
    // Alone, the second line would be code.
    let text = "[a]: u\n    [b]: v\nc";
    assert_eq!(last(text), "\n[a]: u\n    [b]: v\n");
}

#[test]
fn a_long_block_is_cut() {
    let rows = "| c |\n".repeat(5_000);
    let text = format!("| a |\n|---|\n{rows}# h");
    assert_eq!(last(&text), "\n| a |\n|---|\n| c |\n");
}

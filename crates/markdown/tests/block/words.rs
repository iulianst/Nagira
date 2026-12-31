//! The commands that make paragraphs and headings of the blocks that are selected.

use crate::command::{does_nothing, makes};
use nagira_core::ByteRange;
use nagira_core::newline::LineEnding;
use nagira_markdown::edit::BlockType::{self, BulletList, Heading, Paragraph, TaskList};
use nagira_markdown::edit::{Kept, State, block_state, block_type, set_block, set_block_on_row};
use nagira_markdown::split;

#[test]
fn each_level_to_each_other() {
    for from in 1..=6_u8 {
        let marker = "#".repeat(from.into());
        let heading = format!("{marker} «a» *b*\n");
        makes(Paragraph, &heading, "«a» *b*\n");
        makes(Heading(from), "«a» *b*\n", &heading);
        for to in 1..=6_u8 {
            if from == to {
                does_nothing(Heading(to), &heading);
                continue;
            }
            let other = "#".repeat(to.into());
            makes(Heading(to), &heading, &format!("{other} «a» *b*\n"));
            let closed = format!("{marker} a«» {marker}\n");
            makes(Heading(to), &closed, &format!("{other} a«» {other}\n"));
        }
    }
}

#[test]
fn closing_marks_go_with_the_heading() {
    makes(Paragraph, "## «a»  ##\n", "«a» \n");
    makes(Heading(3), "## «a» ##  \n", "### «a» ###  \n");
    // As many as the level of the heading are its own.
    makes(Heading(3), "## «a» ####\n", "### «a» ####\n");
}

#[test]
fn an_underline_stays_for_the_first_two_levels() {
    makes(Heading(2), "«a»\n====\n", "«a»\n----\n");
    makes(Heading(1), "> «a\n> b»\n> --- \n", "> «a\n> b»\n> === \n");
    makes(Heading(1), "- «a»\n  -\n", "- «a»\n  =\n");
    makes(Paragraph, "«a»\n===\n", "«a»\n");
    makes(
        Paragraph,
        "> «a\n> b»\n> ===\n> c\n",
        "> «a\n> b»\n>\n> c\n",
    );
    makes(Paragraph, "> a\n«b»\n> ===\n", "> a\n«b»\n");
    makes(Heading(3), "«a\nb»\n===\n", "### «a b»\n");
    makes(Heading(4), "- «a»\n  ===\n  - b\n", "- #### «a»\n  - b\n");
}

#[test]
fn text_of_several_lines_gets_an_underline_or_one_line() {
    makes(Heading(1), "«a\nb»\n", "«a\nb»\n===\n");
    makes(Heading(2), "«a\nb»", "«a\nb»\n---");
    makes(Heading(1), "> «a\n> b»\n", "> «a\n> b»\n> ===\n");
    makes(Heading(1), "- «a\n  b»\n- c\n", "- «a\n  b»\n  ===\n- c\n");
    // The line above the underline can be without the marker of the quote or the indent.
    makes(Heading(1), "> «a\nb»\n", "> «a\nb»\n> ===\n");
    makes(Heading(2), "- «a\nb»\n", "- «a\nb»\n  ---\n");
    makes(
        Heading(3),
        "> «a  \n> b\\\n>  c\n> d»\n",
        "> ### «a b c d»\n",
    );
    makes(Heading(3), "«a \nb»\n", "### «a b»\n");
    makes(Heading(3), "«$$\nx\n$$»\n", "### «$$ x $$»\n");
    makes(Heading(3), "«a $x\ny$ b»\n", "### «a $x y$ b»\n");
    makes(Heading(3), "«![a\nb](u) c»\n", "### «![a b](u) c»\n");
    // A backslash in code shows.
    makes(Heading(3), "«`a\\\nb`»\n", "### «`a\\ b`»\n");
    makes(Heading(3), "«[a](b\n\"c\")»\n", "### «[a](b \"c\")»\n");
}

#[test]
fn a_blank_line_comes_only_where_blocks_would_run_together() {
    makes(Paragraph, "b\n# «a»\nc\n", "b\n\n«a»\n\nc\n");
    makes(Paragraph, "b\n\n# «a»\n\nc\n", "b\n\n«a»\n\nc\n");
    makes(Paragraph, "# «a»\n---\n", "«a»\n\n---\n");
    makes(Paragraph, "# «a»\n***\n", "«a»\n***\n");
    makes(Paragraph, "# «a»\n# b\n- c\n", "«a»\n# b\n- c\n");
    makes(Paragraph, "# «a»\n- c\n", "«a»\n- c\n");
    makes(Paragraph, "# «a»\n2. c\n", "«a»\n\n2. c\n");
    makes(Paragraph, "# «a»\n    c\n", "«a»\n\n    c\n");
    makes(Paragraph, "# «a»\n===\n", "«a»\n\n===\n");
    makes(Paragraph, "# «a\n## b\n# c»\n", "«a\n\nb\n\nc»\n");
    makes(Paragraph, "> b\n> # «a»\n> c\n", "> b\n>\n> «a»\n>\n> c\n");
    makes(Paragraph, "> b\n# «a»\n", "> b\n\n«a»\n");
    makes(Paragraph, "- b\n# «a»\n", "- b\n\n«a»\n");
    makes(Paragraph, "- b\n  # «a»\n  c\n", "- b\n\n  «a»\n\n  c\n");
    makes(Paragraph, "| b |\n|---|\n# «a»\n", "| b |\n|---|\n\n«a»\n");
    // Without it, this would be front matter.
    makes(
        Paragraph,
        "---\n# «a: b»\n\n---\n",
        "---\n\n«a: b»\n\n---\n",
    );
    makes(Heading(3), "b\n\n«a»\n\nc\n", "b\n\n### «a»\n\nc\n");
}

#[test]
fn text_in_an_item_changes_and_the_item_stays() {
    makes(Heading(2), "- «a»\n- b\n", "- ## «a»\n- b\n");
    makes(Heading(2), "- a\n\n  «b»\n", "- a\n\n  ## «b»\n");
    makes(Paragraph, "1. # «a»\n   b\n", "1. «a»\n\n   b\n");
    makes(Heading(1), "- a\n-«»\n", "- a\n- # «»\n");
    makes(Paragraph, "- # «»\n- a\n", "- «»\n- a\n");
}

#[test]
fn a_paragraph_takes_plain_text_out_of_its_item() {
    makes(Paragraph, "- «a»\n", "«a»\n");
    makes(Paragraph, "- «a»\n- b\n", "«a»\n- b\n");
    makes(Paragraph, "1. a\n2. «b»\n3. c\n", "1. a\n\n«b»\n\n3. c\n");
    makes(Paragraph, "- «a\n- b»\n", "«a\n\nb»\n");
    makes(Paragraph, "- [x] «a»\n", "«a»\n");
    makes(Paragraph, "- a\n  - «b»\n", "- a\n\n  «b»\n");
    // What is nested comes out with it.
    makes(Paragraph, "- «a»\n  - b\n\n  c\n", "«a»\n- b\n\nc\n");
    makes(Paragraph, "- «a\n  - b»\n", "«a\n\nb»\n");
    makes(Paragraph, "- - «a»\n", "- «a»\n");
    makes(Paragraph, "- a\n- «»\n- b\n", "- a\n«»\n- b\n");
    // Other text of an item is a paragraph already.
    does_nothing(Paragraph, "- a\n\n  «b»\n");
}

#[test]
fn text_that_looks_like_an_item_becomes_one() {
    makes(Paragraph, "# «1. a»\n", "«1. a»\n");
    makes(Paragraph, "# - «a»\n", "- «a»\n");
    makes(Paragraph, "- # [ ] «a»\n", "- [ ] «a»\n");
}

#[test]
fn a_block_where_it_would_do_harm_stays() {
    // It would be the definition of a link.
    does_nothing(Paragraph, "# «[a]: /u»\n\n[a]\n");
    makes(
        Paragraph,
        "# «b\n\n# [a]: /u\n\n# c»\n\n[a]\n",
        "«b\n\n# [a]: /u\n\nc»\n\n[a]\n",
    );
    // Some of the text would not show.
    does_nothing(Paragraph, "# «***»\n");
    does_nothing(Paragraph, "# «> a»\n");
    does_nothing(Paragraph, "# «```»\n\na\n");
    does_nothing(Paragraph, "# «<!-- a»\n\nb\n");
    does_nothing(Heading(3), "«a #»\n");
    // A marker after a box is text.
    does_nothing(Heading(1), "- [ ] «a»\n");
}

#[test]
fn many_blocks_that_stay_do_not_stop_the_others() {
    for refused in [
        "## <Button>",
        "# ***",
        "# > a",
        "# [a]: /u",
        "# <!-- a",
        "# ```",
        "- # ***",
    ] {
        for gap in ["\n", "\n\n"] {
            for count in [1, 40, 700] {
                let refused = [refused, gap].concat().repeat(count);
                makes(
                    Paragraph,
                    &format!("# «Title\n\n{refused}\n# End»\n"),
                    &format!("«Title\n\n{refused}\nEnd»\n"),
                );
            }
        }
    }
    // Good ones between them change.
    let blocks = |good: &str| format!("# <b>\n\n# <!-- a\n\n{good}\n\n").repeat(100);
    makes(
        Paragraph,
        &format!("# «a\n\n{}# b»\n", blocks("# c")),
        &format!("«a\n\n{}b»\n", blocks("c")),
    );
    let refused = "a #\n\n".repeat(100);
    makes(
        Heading(3),
        &format!("«b\n\n{refused}c»\n"),
        &format!("### «b\n\n{refused}### c»\n"),
    );
}

#[test]
fn a_block_that_would_be_open_stays_beside_others() {
    let code = "~~~\nx\n~~~ b\n~~~~\n\n";
    makes(
        Paragraph,
        &format!("# «a\n\n{code}# b»\n"),
        &format!("«a\n\n{code}b»\n"),
    );
    // The end of the item closes the code.
    let item = "- ```\n  x\n\n";
    makes(
        BulletList,
        &format!("- «a\n\n{item}- b»\n"),
        &format!("«a\n\n{item}b»\n"),
    );
}

#[test]
fn text_that_would_go_in_the_code_above_stays() {
    // The code is open up to the end of its item, and the text below has the indent of that.
    let open = "- a\n  ```\n  b\n  ```>\n\n";
    makes(
        Paragraph,
        &format!("# «t\n\n{open}-\n  \tc\n\n# d»\n"),
        &format!("«t\n\n{open}-\n  \tc\n\nd»\n"),
    );
}

#[test]
fn an_empty_task_beside_a_change_stays() {
    // Its box has no space after it.
    makes(
        Heading(2),
        "# «a\n\n-\n  - [ ]\n  ~~~\n  x\n  ~~~\n\n# b»\n",
        "## «a\n\n- ## \n  - [ ]\n  ~~~\n  x\n  ~~~\n\n## b»\n",
    );
    // This box would show.
    makes(
        TaskList,
        "# «a\n\n> 1.\t#\n\n# b»\n",
        "- [ ] «a\n\n> 1.\t#\n\n- [ ] b»\n",
    );
}

#[test]
fn other_blocks_stay() {
    makes(
        Heading(1),
        "«a\n\n| b |\n|---|\n\n***\n\n<p>\n\n[c]: d\n\n```\ne\n```\n\nf»\n",
        "# «a\n\n| b |\n|---|\n\n***\n\n<p>\n\n[c]: d\n\n```\ne\n```\n\n# f»\n",
    );
    for text in ["| «b» |\n|---|\n", "«***»\n", "<p«»>\n", "[c]: «d»\n"] {
        does_nothing(Heading(1), text);
        does_nothing(Paragraph, text);
    }
    does_nothing(Heading(1), "---\n«a: b»\n---\n");
    does_nothing(Heading(1), "a\n\n«»\n\nb\n");
}

#[test]
fn a_selection_from_the_end_of_a_block_leaves_it() {
    makes(Heading(1), "a«\n\nb»\n", "a«\n\n# b»\n");
    makes(Heading(1), "«a\n\n»b\n", "# «a\n\n»b\n");
}

#[test]
fn mixed_line_endings_stay() {
    let text = "# a\r\n# b\r# c\n\nd\r\ne\n";
    let shifted = set_block(
        text,
        LineEnding::Lf,
        &split(text),
        ByteRange::new(0, text.len() as u32),
        Paragraph,
    );
    let after = shifted.and_then(|shifted| shifted.edited.made.apply(text));
    // A `\n` right after a `\r` would be one line break with it.
    assert_eq!(after.as_deref(), Some("a\r\n\nb\r\r\nc\n\nd\r\ne\n"));
}

fn state(text: &str, range: std::ops::Range<u32>, to: BlockType) -> (bool, bool) {
    let State { is_on, can_apply } = block_state(
        text,
        &split(text),
        ByteRange::new(range.start, range.end),
        to,
    );
    (is_on, can_apply)
}

#[test]
fn the_state_says_what_the_blocks_are() {
    let text = "# a\n\nb\n\n- c\n\n***\n";
    for (range, to, expected) in [
        (3..3, Heading(1), (true, false)),
        (3..3, Heading(2), (false, true)),
        (3..3, Paragraph, (false, true)),
        (5..5, Paragraph, (true, false)),
        (0..6, Heading(1), (false, true)),
        (10..10, Paragraph, (false, true)),
        (10..10, Heading(1), (false, true)),
        (13..13, Paragraph, (false, false)),
        (13..13, Heading(1), (false, false)),
        (4..4, Heading(1), (false, false)),
    ] {
        assert_eq!(state(text, range.clone(), to), expected, "{range:?} {to:?}");
    }
    assert_eq!(state("- [ ] a", 6..6, Heading(1)), (false, false));
    let types = [3, 5, 10, 13].map(|caret| block_type(text, &split(text), caret));
    assert_eq!(
        types,
        [Some(Heading(1)), Some(Paragraph), Some(Paragraph), None]
    );
}

#[test]
fn an_empty_row_gets_the_marker() {
    for (before, after) in [
        ("|", "## |"),
        ("a\n\n|\n\nb\n", "a\n\n## |\n\nb\n"),
        ("a\n|\nb\n", "a\n\n## |\n\nb\n"),
        ("> a\n>\n> |\n", "> a\n>\n> ## |\n"),
    ] {
        let caret = before.find('|').expect("a caret");
        let text = before.replacen('|', "", 1);
        let set = |to, kept: &Kept| {
            set_block_on_row(&text, LineEnding::Lf, &split(&text), caret as u32, to, kept)
        };
        let edited = set(Heading(2), &Kept::default()).expect("it is written");
        let mut made = edited.made.apply(&text).expect("the range fits");
        made.insert(edited.caret as usize, '|');
        assert_eq!(made, after);
        assert_eq!(set(Paragraph, &Kept::default()), None);
        let in_code = Kept {
            is_in_block: true,
            ..Kept::default()
        };
        assert_eq!(set(Heading(2), &in_code), None);
    }
}

#[test]
fn a_row_with_the_indent_of_code_gets_no_marker() {
    let set = |before: &str, to| {
        let caret = before.find('|').expect("a caret");
        let text = before.replacen('|', "", 1);
        let kept = Kept::default();
        set_block_on_row(
            &text,
            LineEnding::Lf,
            &split(&text),
            caret as u32,
            to,
            &kept,
        )
        .is_some()
    };
    for to in [
        Heading(1),
        BulletList,
        TaskList,
        BlockType::Quote,
        BlockType::Code,
    ] {
        for row in [
            "    code\n    |\n",
            "    code\n\n\t|\n",
            "a\n\n     |\n",
            "> a\n>\n>     |\n",
            "- a\n\n      |\n",
        ] {
            assert!(!set(row, to), "{to:?} {row:?}");
        }
        for row in [
            "    code\n\n   |\n",
            "- a\n\n    |\n",
            "> a\n>\n>    |\n",
            "    code|",
        ] {
            assert!(set(row, to), "{to:?} {row:?}");
        }
    }
}

#[test]
fn text_that_looks_like_a_marker_becomes_one() {
    makes(Paragraph, "- [ ]\n  123. «a»\n", "123. «a»\n");
    makes(Paragraph, "# 1. «a»\n", "1. «a»\n");
}

#[test]
fn nested_items_lose_their_markers_together() {
    makes(Paragraph, "-\n  123. [ ] «é b»\n", "-\n  «é b»\n");
    makes(Paragraph, "- «a\n  1. é\tb»\n", "«a\n\né\tb»\n");
}
